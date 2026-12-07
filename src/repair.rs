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
    OpenWith,
    OpenContainingFolder,
    OpenFolder,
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

    pub fn open_with(mode: Mode, path: impl Into<PathBuf>) -> Self {
        Self {
            action: RepairAction::OpenWith,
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

    /// Opens a folder chosen in the folder tree. The folder need not be an indexed entry.
    pub fn open_folder(mode: Mode, path: impl Into<PathBuf>) -> Self {
        Self {
            action: RepairAction::OpenFolder,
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
    /// The default open found no associated app, so the Windows "Open with" chooser was
    /// started instead.
    OpenWithFallback {
        path: PathBuf,
    },
    ParentRefreshed {
        parent: PathBuf,
        missing_file: PathBuf,
        missing_file_removed: bool,
        report: ReconcileReport,
    },
    SubtreeRemoved {
        missing_folder: PathBuf,
        missing_file: PathBuf,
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
                action: RepairAction::OpenWith,
                path,
            } => write!(
                formatter,
                "Started the Open with chooser for '{}'.",
                path.display()
            ),
            Self::Launched {
                action: RepairAction::OpenContainingFolder,
                path,
            } => write!(formatter, "Opened containing folder '{}'.", path.display()),
            Self::Launched {
                action: RepairAction::OpenFolder,
                path,
            } => write!(formatter, "Opened folder '{}'.", path.display()),
            Self::OpenWithFallback { path } => write!(
                formatter,
                "No default app is associated with '{}'; started the Open with chooser.",
                path.display()
            ),
            Self::ParentRefreshed {
                parent, report, ..
            } => write!(
                formatter,
                "Refreshed '{}' ({} updated, {} removed).",
                parent.display(),
                report.upserted,
                report.removed
            ),
            Self::SubtreeRemoved {
                missing_folder,
                report,
                ..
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
    /// Opens `path` with its default handler. A missing file association must be reported
    /// through the raw OS error code so the caller can fall back to the Open with chooser.
    fn open(&self, path: &Path) -> io::Result<()>;
    /// Starts the Windows Open with chooser for `path`.
    fn open_with(&self, path: &Path) -> io::Result<()>;
    /// Opens the folder containing `file_path` with the file selected.
    fn select_in_explorer(&self, file_path: &Path) -> io::Result<()>;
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
        system_shell_open(path)
    }

    fn open_with(&self, path: &Path) -> io::Result<()> {
        start_open_with_dialog(path)
    }

    fn select_in_explorer(&self, file_path: &Path) -> io::Result<()> {
        start_explorer_selection(file_path)
    }
}

const SE_ERR_NOASSOC: i32 = 31;
const ERROR_NO_ASSOCIATION: i32 = 1155;
// HRESULT_FROM_WIN32(ERROR_NO_ASSOCIATION) = 0x80070483.
const HRESULT_NO_ASSOCIATION: i32 = 0x8007_0483_u32 as i32;

/// True only for the documented "no application is associated" codes.
fn is_missing_association(code: i32) -> bool {
    matches!(
        code,
        SE_ERR_NOASSOC | ERROR_NO_ASSOCIATION | HRESULT_NO_ASSOCIATION
    )
}

#[cfg(windows)]
fn system_shell_open(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `file` is NUL-terminated and outlives the call; null pointers select the
    // default verb, no parameters, and no working directory as documented.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(shell_execute_error(code))
    }
}

/// Converts a `ShellExecuteW` result at or below 32 into an `io::Error` that keeps a numeric
/// code. `SE_ERR_NOASSOC` is reported as `ERROR_NO_ASSOCIATION` so its message is accurate.
#[cfg(windows)]
fn shell_execute_error(code: isize) -> io::Error {
    match code {
        0 => io::Error::new(
            io::ErrorKind::OutOfMemory,
            "the system is out of memory or resources",
        ),
        31 => io::Error::from_raw_os_error(ERROR_NO_ASSOCIATION),
        // These ShellExecute codes share their values with the equivalent Win32 errors.
        2 | 3 | 5 | 8 | 11 => io::Error::from_raw_os_error(code as i32),
        other => io::Error::other(format!("ShellExecute failed with code {other}")),
    }
}

#[cfg(not(windows))]
fn system_shell_open(path: &Path) -> io::Result<()> {
    opener::open(path).map_err(|error| io::Error::other(error.to_string()))
}

#[cfg(windows)]
fn start_open_with_dialog(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;

    // rundll32 hands the rest of its command line to OpenAs_RunDLL verbatim, which expects the
    // bare path. The lossless OsStr path is passed without reconstructing it from display text.
    std::process::Command::new("rundll32.exe")
        .arg("shell32.dll,OpenAs_RunDLL")
        .raw_arg(path.as_os_str())
        .spawn()
        .map(|_| ())
}

#[cfg(not(windows))]
fn start_open_with_dialog(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the Open with chooser is only available on Windows",
    ))
}

#[cfg(windows)]
fn start_explorer_selection(file_path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;

    std::process::Command::new("explorer.exe")
        .raw_arg(explorer_select_argument(file_path))
        .spawn()
        .map(|_| ())
}

#[cfg(not(windows))]
fn start_explorer_selection(file_path: &Path) -> io::Result<()> {
    let parent = file_path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "the file has no containing folder",
        )
    })?;
    system_shell_open(parent)
}

/// Builds `/select,"<path>"` from `OsStr` parts. Windows paths cannot contain `"`.
#[cfg_attr(not(windows), allow(dead_code))]
fn explorer_select_argument(file_path: &Path) -> std::ffi::OsString {
    let mut argument = std::ffi::OsString::from("/select,\"");
    argument.push(file_path.as_os_str());
    argument.push("\"");
    argument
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
    if request.action == RepairAction::OpenFolder {
        return open_folder(request, dependencies);
    }

    let (mut index, entry) = match open_indexed_entry(database_path.as_ref(), &request) {
        Ok(indexed) => indexed,
        Err(message) => return failed(&request, request.path.clone(), message),
    };

    match request.action {
        RepairAction::OpenFile | RepairAction::OpenWith => {
            open_file_or_repair(request, &mut index, entry, cancel, dependencies)
        }
        RepairAction::OpenContainingFolder => open_containing_folder(request, entry, dependencies),
        RepairAction::OpenFolder => unreachable!("folder requests return before index lookup"),
    }
}

fn open_folder(request: RepairRequest, dependencies: &RepairDependencies) -> RepairOutcome {
    let folder = request.path.clone();
    match dependencies.filesystem.metadata(&folder) {
        Ok(PathKind::Directory) => launch(&request, folder, dependencies.launcher.as_ref()),
        Ok(PathKind::File | PathKind::Other) => failed(
            &request,
            folder,
            "The selected path is not a folder.".to_owned(),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => failed(
            &request,
            folder,
            "The selected folder is missing.".to_owned(),
        ),
        Err(error) => failed(
            &request,
            folder,
            format!("The selected folder could not be inspected: {error}"),
        ),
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
        Ok(PathKind::File) => launch(&request, entry.full_path, dependencies.launcher.as_ref()),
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
            format!("The indexed file could not be inspected; the index was preserved: {error}"),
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
        Ok(PathKind::Directory) => {
            let launcher = dependencies.launcher.as_ref();
            let file = entry.full_path;
            let result = match dependencies.filesystem.metadata(&file) {
                Ok(PathKind::File) => launcher.select_in_explorer(&file),
                Ok(PathKind::Directory | PathKind::Other) => {
                    return failed(
                        &request,
                        file,
                        "The indexed path no longer refers to a file; the containing folder was not opened."
                            .to_owned(),
                    );
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => launcher.open(&parent),
                Err(error) => {
                    return failed(
                        &request,
                        file,
                        format!(
                            "The indexed file could not be inspected; the containing folder was not opened: {error}"
                        ),
                    );
                }
            };
            match result {
                Ok(()) => RepairOutcome::Launched {
                    action: request.action,
                    path: parent,
                },
                Err(error) => failed(&request, parent, format!("The launch failed: {error}")),
            }
        }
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
    let missing_file_removed = !result
        .entries
        .iter()
        .any(|entry| compare_paths(&entry.full_path, &request.path) == PathRelation::Equal)
        && !result.unverified_paths.iter().any(|path| {
            matches!(
                compare_paths(&request.path, path),
                PathRelation::Equal | PathRelation::Descendant | PathRelation::Ambiguous
            )
        });

    match index.reconcile_ref(&result, || cancel.load(Ordering::SeqCst)) {
        Ok(ReconcileOutcome::Committed(report)) => {
            RepairOutcome::ParentRefreshed {
                parent,
                missing_file: request.path,
                missing_file_removed,
                report,
            }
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
    let (verified_parent, drive) =
        match verify_missing_parent(&missing_parent, dependencies.filesystem.as_ref(), &cancel) {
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

    match index.remove_missing_subtree_ref(&missing_parent, &verified_parent, &drive, |_| {
        cancel.load(Ordering::SeqCst)
    }) {
        Ok(RemovalOutcome::Committed(report)) => RepairOutcome::SubtreeRemoved {
            missing_folder: missing_parent,
            missing_file: request.path,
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
            "The missing parent is not safely below its drive; the index was preserved.".to_owned(),
        ));
    }

    let mut ancestor = missing_parent.parent().ok_or_else(|| {
        MissingParentVerificationError::Failed(
            "The missing parent has no verifiable ancestor; the index was preserved.".to_owned(),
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

fn checkpoint_cancellation(cancel: &AtomicBool) -> Result<(), MissingParentVerificationError> {
    if cancel.load(Ordering::SeqCst) {
        Err(MissingParentVerificationError::Cancelled)
    } else {
        Ok(())
    }
}

fn validate_direct_result(result: &ScanResult, mode: Mode, parent: &Path) -> Result<(), String> {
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
            return Err("the scan returned an entry that overlaps an unverified path".to_owned());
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

fn launch(request: &RepairRequest, path: PathBuf, launcher: &dyn RepairLauncher) -> RepairOutcome {
    if request.action == RepairAction::OpenWith {
        return match launcher.open_with(&path) {
            Ok(()) => RepairOutcome::Launched {
                action: request.action,
                path,
            },
            Err(error) => failed(
                request,
                path,
                format!("The Open with chooser could not be started: {error}"),
            ),
        };
    }

    match launcher.open(&path) {
        Ok(()) => RepairOutcome::Launched {
            action: request.action,
            path,
        },
        Err(error)
            if request.action == RepairAction::OpenFile
                && error.raw_os_error().is_some_and(is_missing_association) =>
        {
            match launcher.open_with(&path) {
                Ok(()) => RepairOutcome::OpenWithFallback { path },
                Err(fallback_error) => failed(
                    request,
                    path,
                    format!(
                        "No default app is associated with this file, and the Open with \
                         chooser could not be started: {fallback_error}"
                    ),
                ),
            }
        }
        Err(error) => failed(request, path, format!("The launch failed: {error}")),
    }
}

fn failed(request: &RepairRequest, path: PathBuf, message: String) -> RepairOutcome {
    RepairOutcome::Failed {
        action: request.action,
        path,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_association_codes_are_recognized() {
        assert!(is_missing_association(31));
        assert!(is_missing_association(1155));
        assert!(is_missing_association(0x8007_0483_u32 as i32));
        assert!(!is_missing_association(2));
        assert!(!is_missing_association(5));
        assert!(!is_missing_association(0));
    }

    #[test]
    fn explorer_select_argument_quotes_the_path() {
        let argument = explorer_select_argument(Path::new(r"C:\Media\My Photo.jpg"));
        assert_eq!(
            argument,
            std::ffi::OsString::from(r#"/select,"C:\Media\My Photo.jpg""#)
        );
    }
}
