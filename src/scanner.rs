use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jwalk::{Parallelism, WalkDir};

use crate::index::{Index, ReconcileOutcome};
use crate::paths::{ascii_fold_key, drive_root, path_key};

const EXCLUDED_DIRECTORIES: [&str; 8] = [
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "AppData",
    "$RECYCLE.BIN",
    "System Volume Information",
    ".git",
    "node_modules",
];

const PROGRESS_ENTRY_INTERVAL: u64 = 500;
const PROGRESS_TIME_INTERVAL: Duration = Duration::from_millis(200);
const DIRECTORY_ATTRIBUTE: u32 = 0x10;
const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

static SCAN_GATE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Mode {
    Media,
    Docs,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Category {
    Image,
    Video,
    Document,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub full_path: PathBuf,
    pub file_name: OsString,
    pub extension: String,
    pub parent_folder: PathBuf,
    pub drive: PathBuf,
    pub size_bytes: u64,
    pub modified_timestamp: i64,
    pub category: Category,
    pub mode: Mode,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanScope {
    Recursive(PathBuf),
    Direct(PathBuf),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanRequest {
    pub mode: Mode,
    pub scopes: Vec<ScanScope>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanResult {
    pub mode: Mode,
    pub entries: Vec<Entry>,
    pub verified_directories: Vec<PathBuf>,
    pub unverified_paths: Vec<PathBuf>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanEvent {
    Progress { count: u64, directory: PathBuf },
    Finished(ScanResult),
    Cancelled,
    Failed(String),
}

pub fn classify_extension(extension: &str) -> Option<(Mode, Category)> {
    const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];
    const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm"];
    const DOCUMENT_EXTENSIONS: &[&str] =
        &["pdf", "docx", "doc", "xlsx", "xls", "pptx", "txt", "md"];

    if IMAGE_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        Some((Mode::Media, Category::Image))
    } else if VIDEO_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        Some((Mode::Media, Category::Video))
    } else if DOCUMENT_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        Some((Mode::Docs, Category::Document))
    } else {
        None
    }
}

pub trait ScanBoundary: Send + Sync {
    fn child_directory_allowed(&self, _directory: &Path) -> io::Result<()> {
        Ok(())
    }

    fn file_metadata(&self, path: &Path) -> io::Result<fs::Metadata> {
        fs::metadata(path)
    }

    fn path_metadata(&self, path: &Path) -> io::Result<fs::Metadata> {
        fs::symlink_metadata(path)
    }

    #[cfg(windows)]
    fn drive_available(&self, drive: &Path) -> bool {
        let key = ascii_fold_key(drive);
        crate::paths::available_drive_roots()
            .iter()
            .any(|root| ascii_fold_key(root) == key)
    }

    #[cfg(not(windows))]
    fn drive_available(&self, _drive: &Path) -> bool {
        true
    }

    fn progress_interval_elapsed(&self, elapsed: Duration) -> bool {
        elapsed >= PROGRESS_TIME_INTERVAL
    }

    fn scan_gate_waiting(&self) {}

    fn directory_visited(&self, _directory: &Path) {}

    fn before_reconcile_commit(&self) {}
}

pub struct SystemBoundary;

impl ScanBoundary for SystemBoundary {}

#[derive(Default)]
struct Shared {
    verified: Vec<PathBuf>,
    unverified: Vec<PathBuf>,
    warnings: Vec<String>,
}

fn lock_shared(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn spawn_scan(
    request: ScanRequest,
    sender: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
) -> JoinHandle<()> {
    spawn_scan_with_boundary(request, sender, cancel, Arc::new(SystemBoundary))
}

pub fn spawn_scan_with_boundary(
    request: ScanRequest,
    sender: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
    boundary: Arc<dyn ScanBoundary>,
) -> JoinHandle<()> {
    spawn_scan_worker(request, sender, cancel, boundary, None)
}

pub fn spawn_scan_and_reconcile(
    request: ScanRequest,
    database_path: PathBuf,
    sender: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
) -> JoinHandle<()> {
    spawn_scan_and_reconcile_with_boundary(
        request,
        database_path,
        sender,
        cancel,
        Arc::new(SystemBoundary),
    )
}

pub fn spawn_scan_and_reconcile_with_boundary(
    request: ScanRequest,
    database_path: PathBuf,
    sender: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
    boundary: Arc<dyn ScanBoundary>,
) -> JoinHandle<()> {
    spawn_scan_worker(request, sender, cancel, boundary, Some(database_path))
}

fn spawn_scan_worker(
    request: ScanRequest,
    sender: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
    boundary: Arc<dyn ScanBoundary>,
    database_path: Option<PathBuf>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let _gate = acquire_scan_gate(boundary.as_ref());
        let mut event = execute_scan(
            &request,
            Arc::clone(&cancel),
            Arc::clone(&boundary),
            &mut |count: u64, directory: &Path| {
                let _ = sender.send(ScanEvent::Progress {
                    count,
                    directory: directory.to_path_buf(),
                });
            },
        );
        if let Some(database_path) = database_path.as_deref() {
            event = reconcile_finished_scan(event, database_path, &cancel, boundary.as_ref());
        }
        let _ = sender.send(event);
    })
}

pub(crate) fn acquire_scan_gate(boundary: &dyn ScanBoundary) -> MutexGuard<'static, ()> {
    match SCAN_GATE.try_lock() {
        Ok(gate) => gate,
        Err(TryLockError::WouldBlock) => {
            boundary.scan_gate_waiting();
            SCAN_GATE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        }
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
    }
}

fn reconcile_finished_scan(
    event: ScanEvent,
    database_path: &Path,
    cancel: &AtomicBool,
    boundary: &dyn ScanBoundary,
) -> ScanEvent {
    let result = match event {
        ScanEvent::Finished(result) => result,
        other => return other,
    };
    if cancel.load(Ordering::SeqCst) {
        return ScanEvent::Cancelled;
    }
    let mut index = match Index::open(database_path) {
        Ok(index) => index,
        Err(error) => {
            return ScanEvent::Failed(format!("scan database could not be opened: {error}"));
        }
    };
    if cancel.load(Ordering::SeqCst) {
        return ScanEvent::Cancelled;
    }
    match index.reconcile_ref(&result, || {
        boundary.before_reconcile_commit();
        cancel.load(Ordering::SeqCst)
    }) {
        Ok(ReconcileOutcome::Committed(_)) => ScanEvent::Finished(result),
        Ok(ReconcileOutcome::Cancelled) => ScanEvent::Cancelled,
        Err(error) => ScanEvent::Failed(format!("scan database commit failed: {error}")),
    }
}

pub fn execute_scan(
    request: &ScanRequest,
    cancel: Arc<AtomicBool>,
    boundary: Arc<dyn ScanBoundary>,
    progress: &mut dyn FnMut(u64, &Path),
) -> ScanEvent {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    let mut count: u64 = 0;
    let mut last_progress = Instant::now();
    let mut last_progress_count: u64 = 0;
    let mut last_directory = None;

    if cancel.load(Ordering::SeqCst) {
        return ScanEvent::Cancelled;
    }

    for scope in &request.scopes {
        if cancel.load(Ordering::SeqCst) {
            return ScanEvent::Cancelled;
        }
        let (root, recursive) = match scope {
            ScanScope::Recursive(path) => (path.as_path(), true),
            ScanScope::Direct(path) => (path.as_path(), false),
        };
        if !root.is_absolute() {
            return ScanEvent::Failed(format!("scan root must be absolute: {}", root.display()));
        }
        if root
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        {
            let mut state = lock_shared(&shared);
            state.unverified.push(root.to_path_buf());
            state
                .warnings
                .push(format!("scan root contains '..': {}", root.display()));
            continue;
        }
        let drive = drive_root(root);
        if !boundary.drive_available(&drive) {
            let mut state = lock_shared(&shared);
            state.unverified.push(root.to_path_buf());
            state
                .warnings
                .push(format!("drive unavailable: {}", drive.display()));
            continue;
        }

        let max_depth = if recursive { usize::MAX } else { 1 };
        let scope_root = root.to_path_buf();
        let dir_shared = Arc::clone(&shared);
        let dir_cancel = Arc::clone(&cancel);
        let dir_boundary = Arc::clone(&boundary);
        let walker = WalkDir::new(root)
            .skip_hidden(false)
            .follow_links(false)
            .max_depth(max_depth)
            .parallelism(Parallelism::Serial)
            .process_read_dir(move |depth, directory, _state, children| {
                if depth.is_none() {
                    let mut pruned = Vec::new();
                    let mut warnings = Vec::new();
                    for child in children.iter_mut() {
                        let child = match child {
                            Ok(child) => child,
                            Err(error) => {
                                warnings.push(format!("{}: {error}", scope_root.display()));
                                pruned.push(scope_root.clone());
                                continue;
                            }
                        };
                        let child_path = child.path();
                        if dir_cancel.load(Ordering::SeqCst) {
                            child.read_children_path = None;
                            continue;
                        }
                        let metadata = match dir_boundary.path_metadata(&child_path) {
                            Ok(metadata) => metadata,
                            Err(error) => {
                                child.read_children_path = None;
                                warnings.push(format!("{}: {error}", child_path.display()));
                                pruned.push(child_path);
                                continue;
                            }
                        };
                        if !is_directory_like(&metadata) {
                            child.read_children_path = None;
                            warnings.push(format!(
                                "scan root is not a directory: {}",
                                child_path.display()
                            ));
                            pruned.push(child_path);
                            continue;
                        }
                        if is_excluded_name(&child_path) || is_link(&metadata) {
                            child.read_children_path = None;
                            pruned.push(child_path);
                            continue;
                        }
                        if let Err(error) = dir_boundary.child_directory_allowed(&child_path) {
                            child.read_children_path = None;
                            warnings.push(format!("{}: {error}", child_path.display()));
                            pruned.push(child_path);
                        }
                    }
                    let mut state = lock_shared(&dir_shared);
                    state.unverified.extend(pruned);
                    state.warnings.extend(warnings);
                    return;
                }

                dir_boundary.directory_visited(directory);
                let mut complete = true;
                let mut pruned = Vec::new();
                let mut warnings = Vec::new();
                for child in children.iter_mut() {
                    let child = match child {
                        Ok(child) => child,
                        Err(error) => {
                            complete = false;
                            warnings.push(format!("{}: {error}", directory.display()));
                            continue;
                        }
                    };
                    if dir_cancel.load(Ordering::SeqCst) {
                        child.read_children_path = None;
                        continue;
                    }
                    if !recursive {
                        child.read_children_path = None;
                        if !child.file_type().is_file() {
                            let child_path = child.path();
                            match dir_boundary.path_metadata(&child_path) {
                                Ok(metadata) if is_link(&metadata) => {
                                    pruned.push(child_path);
                                }
                                Ok(_) => {}
                                Err(error) => {
                                    warnings.push(format!("{}: {error}", child_path.display()));
                                    pruned.push(child_path);
                                }
                            }
                        }
                        continue;
                    }
                    if child.file_type().is_file() {
                        continue;
                    }
                    let child_path = child.path();
                    let metadata = match dir_boundary.path_metadata(&child_path) {
                        Ok(metadata) => metadata,
                        Err(error) => {
                            child.read_children_path = None;
                            warnings.push(format!("{}: {error}", child_path.display()));
                            pruned.push(child_path);
                            continue;
                        }
                    };
                    if !is_directory_like(&metadata) {
                        child.read_children_path = None;
                        warnings.push(format!(
                            "directory changed during traversal: {}",
                            child_path.display()
                        ));
                        pruned.push(child_path);
                        continue;
                    }
                    if is_excluded_name(&child_path) || is_link(&metadata) {
                        child.read_children_path = None;
                        pruned.push(child_path);
                        continue;
                    }
                    if let Err(error) = dir_boundary.child_directory_allowed(&child_path) {
                        child.read_children_path = None;
                        warnings.push(format!("{}: {error}", child_path.display()));
                        pruned.push(child_path);
                    }
                }
                let mut state = lock_shared(&dir_shared);
                state.unverified.extend(pruned);
                state.warnings.extend(warnings);
                if complete {
                    state.verified.push(directory.to_path_buf());
                } else {
                    state.unverified.push(directory.to_path_buf());
                }
            });

        let mut walker = match walker.try_into_iter() {
            Ok(walker) => walker,
            Err(error) => {
                return ScanEvent::Failed(format!(
                    "failed to start traversal for {}: {error}",
                    root.display()
                ));
            }
        };
        for item in &mut walker {
            if cancel.load(Ordering::SeqCst) {
                return ScanEvent::Cancelled;
            }
            let item = match item {
                Ok(item) => item,
                Err(error) => {
                    let path = error
                        .path()
                        .map_or_else(|| root.to_path_buf(), Path::to_path_buf);
                    let mut state = lock_shared(&shared);
                    state.warnings.push(format!("{}: {error}", path.display()));
                    state.unverified.push(path);
                    continue;
                }
            };
            count += 1;
            let path = item.path();
            let current_directory = if item.depth() == 0 || item.file_type().is_dir() {
                path.clone()
            } else {
                path.parent().unwrap_or(root).to_path_buf()
            };
            last_directory = Some(current_directory.clone());
            if last_progress_count == 0
                || count.is_multiple_of(PROGRESS_ENTRY_INTERVAL)
                || boundary.progress_interval_elapsed(last_progress.elapsed())
            {
                progress(count, &current_directory);
                last_progress = Instant::now();
                last_progress_count = count;
            }
            if cancel.load(Ordering::SeqCst) {
                return ScanEvent::Cancelled;
            }
            if let Some(error) = item.read_children_error.as_ref() {
                let mut state = lock_shared(&shared);
                state.warnings.push(format!("{}: {error}", path.display()));
                state.unverified.push(path.clone());
            }
            if item.depth() == 0 && !item.file_type().is_dir() {
                continue;
            }
            if !item.file_type().is_file() {
                continue;
            }
            let Some(extension) = path
                .extension()
                .map(|value| value.to_string_lossy().into_owned())
            else {
                continue;
            };
            let Some((mode, category)) = classify_extension(&extension) else {
                continue;
            };
            if mode != request.mode {
                continue;
            }
            if !seen.insert(path_key(&path)) {
                continue;
            }
            match read_file_facts(boundary.as_ref(), &path) {
                Ok((size_bytes, modified_timestamp)) => entries.push(Entry {
                    full_path: path.clone(),
                    file_name: path
                        .file_name()
                        .map(OsStr::to_os_string)
                        .unwrap_or_default(),
                    extension,
                    parent_folder: path.parent().map(Path::to_path_buf).unwrap_or_default(),
                    drive: drive_root(&path),
                    size_bytes,
                    modified_timestamp,
                    category,
                    mode: request.mode,
                }),
                Err(error) => {
                    let mut state = lock_shared(&shared);
                    state.warnings.push(format!("{}: {error}", path.display()));
                    state.unverified.push(path);
                }
            }
        }
    }

    if cancel.load(Ordering::SeqCst) {
        return ScanEvent::Cancelled;
    }
    if count != last_progress_count {
        if let Some(directory) = last_directory.as_deref() {
            progress(count, directory);
        }
    }

    let state = std::mem::take(&mut *lock_shared(&shared));
    let unverified = dedupe_paths(state.unverified);
    let unverified_keys: HashSet<Vec<u8>> = unverified.iter().map(|path| path_key(path)).collect();
    let verified_directories = dedupe_paths(state.verified)
        .into_iter()
        .filter(|path| !unverified_keys.contains(&path_key(path)))
        .collect();

    let result = ScanResult {
        mode: request.mode,
        entries,
        verified_directories,
        unverified_paths: unverified,
        warnings: state.warnings,
    };
    if cancel.load(Ordering::SeqCst) {
        ScanEvent::Cancelled
    } else {
        ScanEvent::Finished(result)
    }
}

fn dedupe_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|path| seen.insert(path_key(path)))
        .collect()
}

fn is_excluded_name(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        EXCLUDED_DIRECTORIES
            .iter()
            .any(|excluded| name.to_string_lossy().eq_ignore_ascii_case(excluded))
    })
}

fn read_file_facts(boundary: &dyn ScanBoundary, path: &Path) -> io::Result<(u64, i64)> {
    let path_metadata = boundary.path_metadata(path)?;
    if is_link(&path_metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "path is a link or reparse point",
        ));
    }
    let metadata = boundary.file_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "path changed and is no longer a regular file",
        ));
    }
    let modified = metadata.modified()?;
    Ok((metadata.len(), unix_seconds(modified)))
}

fn unix_seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_secs()).unwrap_or(i64::MAX),
        Err(error) => -i64::try_from(error.duration().as_secs()).unwrap_or(i64::MAX),
    }
}

#[cfg(windows)]
fn file_attributes(metadata: &fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes()
}

#[cfg(not(windows))]
fn file_attributes(_metadata: &fs::Metadata) -> u32 {
    0
}

fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    file_attributes(metadata) & REPARSE_POINT_ATTRIBUTE != 0
}

fn is_link(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || is_reparse_point(metadata)
}

fn is_directory_like(metadata: &fs::Metadata) -> bool {
    metadata.is_dir()
        || metadata.file_type().is_symlink()
        || (is_reparse_point(metadata) && file_attributes(metadata) & DIRECTORY_ATTRIBUTE != 0)
}
