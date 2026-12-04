use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;

use crate::index::{
    Index, QueryFilter, ReconcileOutcome, ReconcileReport, RemovalOutcome, RemovalReport,
};
use crate::paths::{compare_paths, drive_root, is_absolute_path, PathRelation};
use crate::scanner::{
    acquire_scan_gate, execute_scan, Mode, ScanEvent, ScanRequest, ScanResult, ScanScope,
    SystemBoundary,
};

const LOOKUP_PAGE_SIZE: u32 = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepairAction {
    OpenFile,
    OpenContainingFolder,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepairRequest {
    pub action: RepairAction,
    pub mode: Mode,
    pub path: PathBuf,
}

impl RepairRequest {
    pub fn open_file(mode: Mode, path: impl Into<PathBuf>) -> Self {
        Self {
            action: RepairAction::OpenFile,
            mode,
            path: path.into(),
        }
    }

    pub fn open_containing_folder(mode: Mode, path: impl Into<PathBuf>) -> Self {
        Self {
            action: RepairAction::OpenContainingFolder,
            mode,
            path: path.into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RepairOutcome {
    Launched {
        action: RepairAction,
        path: PathBuf,
    },
    ParentRefreshed {
        parent: PathBuf,
        report: ReconcileReport,
    },
    SubtreeRemoved {
        missing_folder: PathBuf,
        report: RemovalReport,
    },
    Cancelled {
        action: RepairAction,
        path: PathBuf,
    },
    Failed {
        action: RepairAction,
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for RepairOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Launched {
                action: RepairAction::OpenFile,
                path,
            } => write!(formatter, "Opened file '{}'.", path.display()),
            Self::Launched {
                action: RepairAction::OpenContainingFolder,
                path,
            } => write!(formatter, "Opened containing folder '{}'.", path.display()),
            Self::ParentRefreshed { parent, report } => write!(
                formatter,
                "Refreshed '{}' ({} updated, {} removed).",
                parent.display(),
                report.upserted,
                report.removed
            ),
            Self::SubtreeRemoved {
                missing_folder,
                report,
            } => write!(
                formatter,
                "Removed {} indexed entries under missing folder '{}'.",
                report.removed,
                missing_folder.display()
            ),
            Self::Cancelled { .. } => formatter.write_str("The repair action was cancelled."),
            Self::Failed { message, .. } => formatter.write_str(message),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathKind {
    File,
    Directory,
    Other,
}

pub trait RepairFileSystem: Send + Sync {
    fn metadata(&self, path: &Path) -> io::Result<PathKind>;
}

pub trait RepairLauncher: Send + Sync {
    fn open(&self, path: &Path) -> io::Result<()>;
}

pub trait RepairScanner: Send + Sync {
    fn scan_direct(&self, request: ScanRequest, cancel: Arc<AtomicBool>) -> ScanEvent;
}

#[derive(Clone)]
pub struct RepairDependencies {
    filesystem: Arc<dyn RepairFileSystem>,
    launcher: Arc<dyn RepairLauncher>,
    scanner: Arc<dyn RepairScanner>,
}

impl RepairDependencies {
    pub fn new<FileSystem, Launcher, Scanner>(
        filesystem: Arc<FileSystem>,
        launcher: Arc<Launcher>,
        scanner: Arc<Scanner>,
    ) -> Self
    where
        FileSystem: RepairFileSystem + 'static,
        Launcher: RepairLauncher + 'static,
        Scanner: RepairScanner + 'static,
    {
        Self {
            filesystem,
            launcher,
            scanner,
        }
    }

    pub fn system() -> Self {
        Self::new(
            Arc::new(SystemRepairFileSystem),
            Arc::new(SystemRepairLauncher),
            Arc::new(SystemRepairScanner),
        )
    }
}

pub struct SystemRepairFileSystem;

impl RepairFileSystem for SystemRepairFileSystem {
    fn metadata(&self, path: &Path) -> io::Result<PathKind> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if is_link_or_reparse_point(&metadata) => {
                return Ok(PathKind::Other);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }

        match fs::metadata(path) {
            Ok(metadata) => Ok(classify_metadata(&metadata)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match fs::symlink_metadata(path) {
                    Ok(metadata) if is_link_or_reparse_point(&metadata) => Ok(PathKind::Other),
                    Ok(_) => Err(error),
                    Err(second_error) if second_error.kind() == io::ErrorKind::NotFound => {
                        Err(error)
                    }
                    Err(second_error) => Err(second_error),
                }
            }
            Err(error) => Err(error),
        }
    }
}

fn classify_metadata(metadata: &fs::Metadata) -> PathKind {
    if metadata.is_file() {
        PathKind::File
    } else if metadata.is_dir() {
        PathKind::Directory
    } else {
        PathKind::Other
    }
}

fn is_link_or_reparse_point(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT_ATTRIBUTE != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub struct SystemRepairLauncher;

impl RepairLauncher for SystemRepairLauncher {
    fn open(&self, path: &Path) -> io::Result<()> {
        opener::open(path)
            .map_err(|error| io::Error::new(io::ErrorKind::Other, error.to_string()))
    }
}

pub struct SystemRepairScanner;

impl RepairScanner for SystemRepairScanner {
    fn scan_direct(&self, request: ScanRequest, cancel: Arc<AtomicBool>) -> ScanEvent {
        execute_scan(
            &request,
            cancel,
            Arc::new(SystemBoundary),
            &mut |_: u64, _: &Path| {},
        )
    }
}

pub fn execute_repair(
    request: RepairRequest,
    database_path: impl AsRef<Path>,
    cancel: Arc<AtomicBool>,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    if cancel.load(Ordering::SeqCst) {
        return RepairOutcome::Cancelled {
            action: request.action,
            path: request.path,
        };
    }
    if let Err(message) = validate_action_path(&request.path) {
        return failed(&request, request.path.clone(), message);
    }

    let (mut index, entry) = match open_indexed_entry(database_path.as_ref(), &request) {
        Ok(indexed) => indexed,
        Err(message) => return failed(&request, request.path.clone(), message),
    };

    match request.action {
        RepairAction::OpenFile => {
            open_file_or_repair(request, &mut index, entry, cancel, dependencies)
        }
        RepairAction::OpenContainingFolder => {
            open_containing_folder(request, entry, dependencies)
        }
    }
}

pub fn spawn_repair(
    request: RepairRequest,
    database_path: PathBuf,
    sender: Sender<RepairOutcome>,
    cancel: Arc<AtomicBool>,
) -> JoinHandle<()> {
    spawn_repair_with_dependencies(
        request,
        database_path,
        sender,
        cancel,
        RepairDependencies::system(),
    )
}

pub fn spawn_repair_with_dependencies(
    request: RepairRequest,
    database_path: PathBuf,
    sender: Sender<RepairOutcome>,
    cancel: Arc<AtomicBool>,
    dependencies: RepairDependencies,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let outcome = execute_repair(request, &database_path, cancel, &dependencies);
        let _ = sender.send(outcome);
    })
}

fn open_indexed_entry(
    database_path: &Path,
    request: &RepairRequest,
) -> Result<(Index, crate::scanner::Entry), String> {
    let index = Index::open(database_path)
        .map_err(|error| format!("The index could not be opened: {error}"))?;
    if request.path.parent().is_none() {
        return Err("The requested indexed path has no containing folder.".to_owned());
    }
    let mut filter = QueryFilter::new(request.mode);
    // The recursive range for a file path matches only that file's identity key.
    filter.parent_folder = Some(request.path.clone());
    filter.limit = LOOKUP_PAGE_SIZE;

    loop {
        let page = index
            .query(filter.clone())
            .map_err(|error| format!("The indexed entry could not be looked up: {error}"))?;
        let page_length = page.entries.len() as u64;
        for entry in page.entries {
            if compare_paths(&entry.full_path, &request.path) == PathRelation::Equal {
                return Ok((index, entry));
            }
        }
        filter.offset += page_length;
        if page_length == 0 || filter.offset >= page.total {
            break;
        }
    }

    Err("The requested path is not present in the active mode's index.".to_owned())
}

fn open_file_or_repair(
    request: RepairRequest,
    index: &mut Index,
    entry: crate::scanner::Entry,
    cancel: Arc<AtomicBool>,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    match dependencies.filesystem.metadata(&entry.full_path) {
        Ok(PathKind::File) => launch(
            &request,
            entry.full_path,
            dependencies.launcher.as_ref(),
        ),
        Ok(PathKind::Directory | PathKind::Other) => failed(
            &request,
            entry.full_path,
            "The indexed file path now refers to a non-file item; the index was preserved."
                .to_owned(),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            repair_missing_file(request, index, entry, cancel, dependencies)
        }
        Err(error) => failed(
            &request,
            entry.full_path,
            format!(
                "The indexed file could not be inspected; the index was preserved: {error}"
            ),
        ),
    }
}

fn open_containing_folder(
    request: RepairRequest,
    entry: crate::scanner::Entry,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    let parent = entry.parent_folder;
    if let Err(message) = validate_action_path(&parent) {
        return failed(
            &request,
            parent,
            format!("The containing folder is unsafe to open: {message}"),
        );
    }

    match dependencies.filesystem.metadata(&parent) {
        Ok(PathKind::Directory) => launch(&request, parent, dependencies.launcher.as_ref()),
        Ok(PathKind::File | PathKind::Other) => failed(
            &request,
            parent,
            "The containing folder path now refers to a non-folder item.".to_owned(),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => failed(
            &request,
            parent,
            "The containing folder is missing; no file was launched.".to_owned(),
        ),
        Err(error) => failed(
            &request,
            parent,
            format!("The containing folder could not be inspected: {error}"),
        ),
    }
}

fn repair_missing_file(
    request: RepairRequest,
    index: &mut Index,
    entry: crate::scanner::Entry,
    cancel: Arc<AtomicBool>,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    let parent = entry.parent_folder;
    if let Err(message) = validate_action_path(&parent) {
        return failed(
            &request,
            entry.full_path,
            format!("The indexed parent is unsafe for repair: {message}"),
        );
    }

    match dependencies.filesystem.metadata(&parent) {
        Ok(PathKind::Directory) => {
            refresh_direct_parent(request, index, parent, cancel, dependencies)
        }
        Ok(PathKind::File | PathKind::Other) => failed(
            &request,
            entry.full_path,
            "The indexed parent path now refers to a non-folder item; the index was preserved."
                .to_owned(),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            remove_missing_parent(request, index, parent, cancel, dependencies)
        }
        Err(error) => failed(
            &request,
            entry.full_path,
            format!(
                "The indexed parent folder could not be inspected; the index was preserved: \
                 {error}"
            ),
        ),
    }
}

fn refresh_direct_parent(
    request: RepairRequest,
    index: &mut Index,
    parent: PathBuf,
    cancel: Arc<AtomicBool>,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    let _gate = acquire_scan_gate(&SystemBoundary);
    if cancel.load(Ordering::SeqCst) {
        return RepairOutcome::Cancelled {
            action: request.action,
            path: request.path,
        };
    }
    let scan_request = ScanRequest {
        mode: request.mode,
        scopes: vec![ScanScope::Direct(parent.clone())],
    };
    let event = dependencies
        .scanner
        .scan_direct(scan_request, Arc::clone(&cancel));
    let result = match event {
        ScanEvent::Finished(result) => result,
        ScanEvent::Cancelled => {
            return RepairOutcome::Cancelled {
                action: request.action,
                path: request.path,
            };
        }
        ScanEvent::Failed(error) => {
            return failed(
                &request,
                parent,
                format!("The direct parent repair scan failed; the index was preserved: {error}"),
            );
        }
        ScanEvent::Progress { .. } => {
            return failed(
                &request,
                parent,
                "The direct parent repair scanner returned progress as its final outcome; the \
                 index was preserved."
                    .to_owned(),
            );
        }
    };

    if let Err(message) = validate_direct_result(&result, request.mode, &parent) {
        return failed(
            &request,
            parent,
            format!("The direct parent repair was not safely verified: {message}"),
        );
    }

    if cancel.load(Ordering::SeqCst) {
        return RepairOutcome::Cancelled {
            action: request.action,
            path: request.path,
        };
    }
    match index.reconcile_ref(&result, || cancel.load(Ordering::SeqCst)) {
        Ok(ReconcileOutcome::Committed(report)) => {
            RepairOutcome::ParentRefreshed { parent, report }
        }
        Ok(ReconcileOutcome::Cancelled) => RepairOutcome::Cancelled {
            action: request.action,
            path: request.path,
        },
        Err(error) => failed(
            &request,
            parent,
            format!("The direct parent repair could not be committed: {error}"),
        ),
    }
}

fn remove_missing_parent(
    request: RepairRequest,
    index: &mut Index,
    missing_parent: PathBuf,
    cancel: Arc<AtomicBool>,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    let _gate = acquire_scan_gate(&SystemBoundary);
    if cancel.load(Ordering::SeqCst) {
        return RepairOutcome::Cancelled {
            action: request.action,
            path: request.path,
        };
    }
    let (verified_parent, drive) = match verify_missing_parent(
        &missing_parent,
        dependencies.filesystem.as_ref(),
        &cancel,
    ) {
        Ok(verified) => verified,
        Err(MissingParentVerificationError::Cancelled) => {
            return RepairOutcome::Cancelled {
                action: request.action,
                path: request.path,
            };
        }
        Err(MissingParentVerificationError::Failed(message)) => {
            return failed(&request, missing_parent, message);
        }
    };

    match index.remove_missing_subtree_ref(
        &missing_parent,
        &verified_parent,
        &drive,
        |_| cancel.load(Ordering::SeqCst),
    ) {
        Ok(RemovalOutcome::Committed(report)) => RepairOutcome::SubtreeRemoved {
            missing_folder: missing_parent,
            report,
        },
        Ok(RemovalOutcome::Cancelled) => RepairOutcome::Cancelled {
            action: request.action,
            path: request.path,
        },
        Err(error) => failed(
            &request,
            missing_parent,
            format!("The verified missing-folder subtree could not be removed: {error}"),
        ),
    }
}

enum MissingParentVerificationError {
    Cancelled,
    Failed(String),
}

fn verify_missing_parent(
    missing_parent: &Path,
    filesystem: &dyn RepairFileSystem,
    cancel: &AtomicBool,
) -> Result<(PathBuf, PathBuf), MissingParentVerificationError> {
    if let Err(message) = validate_action_path(missing_parent) {
        return Err(MissingParentVerificationError::Failed(format!(
            "The missing parent is unsafe for verified deletion: {message}"
        )));
    }
    let drive = drive_root(missing_parent);
    if let Err(message) = validate_action_path(&drive) {
        return Err(MissingParentVerificationError::Failed(format!(
            "The drive could not be verified: {message}"
        )));
    }
    if compare_paths(missing_parent, &drive) != PathRelation::Descendant {
        return Err(MissingParentVerificationError::Failed(
            "The missing parent is not safely below its drive; the index was preserved."
                .to_owned(),
        ));
    }

    let mut ancestor = missing_parent.parent().ok_or_else(|| {
        MissingParentVerificationError::Failed(
            "The missing parent has no verifiable ancestor; the index was preserved."
                .to_owned(),
        )
    })?;
    let mut verified_parent = None;
    loop {
        checkpoint_cancellation(cancel)?;
        if !matches!(
            compare_paths(ancestor, &drive),
            PathRelation::Equal | PathRelation::Descendant
        ) {
            return Err(MissingParentVerificationError::Failed(
                "A missing-parent ancestor is ambiguous or outside the drive; the index was \
                 preserved."
                    .to_owned(),
            ));
        }
        match filesystem.metadata(ancestor) {
            Ok(PathKind::Directory) => {
                if verified_parent.is_none() {
                    verified_parent = Some(ancestor.to_path_buf());
                }
            }
            Ok(PathKind::File) => {
                return Err(MissingParentVerificationError::Failed(format!(
                    "A missing-parent ancestor is a file instead of a directory ('{}'); the \
                     index was preserved.",
                    ancestor.display()
                )));
            }
            Ok(PathKind::Other) => {
                return Err(MissingParentVerificationError::Failed(format!(
                    "A missing-parent ancestor is a link, reparse point, or other unverifiable \
                     item ('{}'); the index was preserved.",
                    ancestor.display()
                )));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if compare_paths(ancestor, &drive) == PathRelation::Equal {
                    return Err(MissingParentVerificationError::Failed(format!(
                        "The drive '{}' is missing or unreachable; the index was preserved.",
                        drive.display()
                    )));
                }
                if verified_parent.is_some() {
                    return Err(MissingParentVerificationError::Failed(format!(
                        "A higher ancestor ('{}') disappeared or became unreachable after the \
                         nearest existing directory was verified; the index was preserved.",
                        ancestor.display()
                    )));
                }
            }
            Err(error) => {
                return Err(MissingParentVerificationError::Failed(format!(
                    "A missing-parent ancestor ('{}') could not be inspected; the index was \
                     preserved: {error}",
                    ancestor.display()
                )));
            }
        }

        if compare_paths(ancestor, &drive) == PathRelation::Equal {
            break;
        }
        ancestor = ancestor.parent().ok_or_else(|| {
            MissingParentVerificationError::Failed(
                "The ancestor walk ended before reaching the verified drive; the index was \
                 preserved."
                    .to_owned(),
            )
        })?;
    }

    let verified_parent = verified_parent.ok_or_else(|| {
        MissingParentVerificationError::Failed(
            "No real directory ancestor could verify the missing parent; the index was \
             preserved."
                .to_owned(),
        )
    })?;

    if compare_paths(missing_parent, &verified_parent) != PathRelation::Descendant {
        return Err(MissingParentVerificationError::Failed(
            "The verified ancestor is not an unambiguous strict parent of the missing path; \
             the index was preserved."
                .to_owned(),
        ));
    }

    checkpoint_cancellation(cancel)?;
    match filesystem.metadata(missing_parent) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Ok(PathKind::Directory | PathKind::File | PathKind::Other) => {
            return Err(MissingParentVerificationError::Failed(
                "The missing parent became present during verification; the index was \
                 preserved."
                    .to_owned(),
            ));
        }
        Err(error) => {
            return Err(MissingParentVerificationError::Failed(format!(
                "The missing parent could not be rechecked before deletion; the index was \
                 preserved: {error}"
            )));
        }
    }
    checkpoint_cancellation(cancel)?;

    Ok((verified_parent, drive))
}

fn checkpoint_cancellation(
    cancel: &AtomicBool,
) -> Result<(), MissingParentVerificationError> {
    if cancel.load(Ordering::SeqCst) {
        Err(MissingParentVerificationError::Cancelled)
    } else {
        Ok(())
    }
}

fn validate_direct_result(
    result: &ScanResult,
    mode: Mode,
    parent: &Path,
) -> Result<(), String> {
    if result.mode != mode {
        return Err("the scan returned the wrong mode".to_owned());
    }
    if !result
        .verified_directories
        .iter()
        .any(|directory| compare_paths(directory, parent) == PathRelation::Equal)
    {
        return Err("the parent folder was not verified".to_owned());
    }
    if result
        .verified_directories
        .iter()
        .any(|directory| compare_paths(directory, parent) != PathRelation::Equal)
    {
        return Err("the scan verified a location outside the direct parent scope".to_owned());
    }
    if result
        .unverified_paths
        .iter()
        .any(|path| compare_paths(path, parent) != PathRelation::Descendant)
    {
        return Err(
            "the scan returned an unverified path that is not strictly inside the direct parent"
                .to_owned(),
        );
    }
    for entry in &result.entries {
        if entry.mode != mode {
            return Err("the scan returned an entry for another mode".to_owned());
        }
        validate_action_path(&entry.full_path)?;
        validate_action_path(&entry.parent_folder)?;
        let direct_parent = entry
            .full_path
            .parent()
            .ok_or_else(|| "a scanned entry has no parent".to_owned())?;
        if compare_paths(direct_parent, parent) != PathRelation::Equal
            || compare_paths(&entry.parent_folder, parent) != PathRelation::Equal
        {
            return Err("the scan returned a non-direct or differently rooted entry".to_owned());
        }
        if result.unverified_paths.iter().any(|path| {
            !matches!(
                compare_paths(&entry.full_path, path),
                PathRelation::Disjoint
            )
        }) {
            return Err(
                "the scan returned an entry that overlaps an unverified path".to_owned(),
            );
        }
    }
    Ok(())
}

fn validate_action_path(path: &Path) -> Result<(), String> {
    if !is_absolute_path(path) {
        return Err("the path is not absolute".to_owned());
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("the path contains a parent-directory component".to_owned());
    }
    Ok(())
}

fn launch(
    request: &RepairRequest,
    path: PathBuf,
    launcher: &dyn RepairLauncher,
) -> RepairOutcome {
    match launcher.open(&path) {
        Ok(()) => RepairOutcome::Launched {
            action: request.action,
            path,
        },
        Err(error) => failed(
            request,
            path,
            format!("The launch failed: {error}"),
        ),
    }
}

fn failed(
    request: &RepairRequest,
    path: PathBuf,
    message: String,
) -> RepairOutcome {
    RepairOutcome::Failed {
        action: request.action,
        path,
        message,
    }
}
