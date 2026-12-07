use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

use shiori::index::{Index, QueryFilter};
use shiori::paths::{compare_paths, drive_root, path_key, PathRelation};
use shiori::repair::{
    execute_repair, PathKind, RepairAction, RepairDependencies, RepairFileSystem, RepairLauncher,
    RepairOutcome, RepairRequest, RepairScanner,
};
use shiori::scanner::{
    spawn_scan_with_boundary, Category, Entry, Mode, ScanBoundary, ScanEvent, ScanRequest,
    ScanResult, ScanScope,
};

#[derive(Clone, Copy)]
enum MetadataResponse {
    Kind(PathKind),
    Error(io::ErrorKind),
}

#[derive(Default)]
struct StubFileSystem {
    responses: HashMap<Vec<u8>, MetadataResponse>,
    calls: Mutex<Vec<PathBuf>>,
    cancel_on_metadata: Option<(Vec<u8>, Arc<AtomicBool>)>,
}

impl StubFileSystem {
    fn with(responses: Vec<(PathBuf, MetadataResponse)>) -> Self {
        Self {
            responses: responses
                .into_iter()
                .map(|(path, response)| (path_key(&path), response))
                .collect(),
            calls: Mutex::new(Vec::new()),
            cancel_on_metadata: None,
        }
    }

    fn cancel_when_metadata(mut self, path: &Path, cancel: Arc<AtomicBool>) -> Self {
        self.cancel_on_metadata = Some((path_key(path), cancel));
        self
    }

    fn calls(&self) -> Vec<PathBuf> {
        self.calls.lock().unwrap().clone()
    }
}

impl RepairFileSystem for StubFileSystem {
    fn metadata(&self, path: &Path) -> io::Result<PathKind> {
        self.calls.lock().unwrap().push(path.to_path_buf());
        if let Some((cancel_path, cancel)) = &self.cancel_on_metadata {
            if path_key(path).as_slice() == cancel_path.as_slice() {
                cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        match self
            .responses
            .get(&path_key(path))
            .copied()
            .unwrap_or_else(|| panic!("unexpected metadata request for {}", path.display()))
        {
            MetadataResponse::Kind(kind) => Ok(kind),
            MetadataResponse::Error(kind) => Err(io::Error::new(kind, "injected filesystem error")),
        }
    }
}

#[derive(Default)]
struct RecordingLauncher {
    calls: Mutex<Vec<PathBuf>>,
    open_with_calls: Mutex<Vec<PathBuf>>,
    select_calls: Mutex<Vec<PathBuf>>,
    failure: Option<io::ErrorKind>,
    open_raw_error: Option<i32>,
}

impl RecordingLauncher {
    fn failing(kind: io::ErrorKind) -> Self {
        Self {
            failure: Some(kind),
            ..Self::default()
        }
    }

    /// Fails only the default `open` with a raw OS error code.
    fn open_failing_with_code(code: i32) -> Self {
        Self {
            open_raw_error: Some(code),
            ..Self::default()
        }
    }

    fn calls(&self) -> Vec<PathBuf> {
        self.calls.lock().unwrap().clone()
    }

    fn open_with_calls(&self) -> Vec<PathBuf> {
        self.open_with_calls.lock().unwrap().clone()
    }

    fn select_calls(&self) -> Vec<PathBuf> {
        self.select_calls.lock().unwrap().clone()
    }

    fn result(&self) -> io::Result<()> {
        match self.failure {
            Some(kind) => Err(io::Error::new(kind, "injected launch failure")),
            None => Ok(()),
        }
    }
}

impl RepairLauncher for RecordingLauncher {
    fn open(&self, path: &Path) -> io::Result<()> {
        self.calls.lock().unwrap().push(path.to_path_buf());
        if let Some(code) = self.open_raw_error {
            return Err(io::Error::from_raw_os_error(code));
        }
        self.result()
    }

    fn open_with(&self, path: &Path) -> io::Result<()> {
        self.open_with_calls
            .lock()
            .unwrap()
            .push(path.to_path_buf());
        self.result()
    }

    fn select_in_explorer(&self, file_path: &Path) -> io::Result<()> {
        self.select_calls
            .lock()
            .unwrap()
            .push(file_path.to_path_buf());
        self.result()
    }
}

struct RecordingScanner {
    result: Mutex<Option<ScanEvent>>,
    requests: Mutex<Vec<ScanRequest>>,
}

impl RecordingScanner {
    fn returning(event: ScanEvent) -> Self {
        Self {
            result: Mutex::new(Some(event)),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn unused() -> Self {
        Self {
            result: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<ScanRequest> {
        self.requests.lock().unwrap().clone()
    }
}

struct ScannerBarrier {
    entered: mpsc::Sender<()>,
    released: Mutex<bool>,
    release: Condvar,
}

impl ScannerBarrier {
    fn new(entered: mpsc::Sender<()>) -> Self {
        Self {
            entered,
            released: Mutex::new(false),
            release: Condvar::new(),
        }
    }

    fn wait(&self) {
        let _ = self.entered.send(());
        let mut released = self.released.lock().unwrap();
        while !*released {
            released = self.release.wait(released).unwrap();
        }
    }

    fn release(&self) {
        let mut released = self.released.lock().unwrap();
        *released = true;
        self.release.notify_all();
    }
}

struct BlockingScanner {
    barrier: Arc<ScannerBarrier>,
    result: Mutex<Option<ScanEvent>>,
}

impl BlockingScanner {
    fn returning(barrier: Arc<ScannerBarrier>, event: ScanEvent) -> Self {
        Self {
            barrier,
            result: Mutex::new(Some(event)),
        }
    }
}

impl RepairScanner for BlockingScanner {
    fn scan_direct(&self, _request: ScanRequest, _cancel: Arc<AtomicBool>) -> ScanEvent {
        self.barrier.wait();
        self.result
            .lock()
            .unwrap()
            .take()
            .expect("blocking scanner invoked once")
    }
}

struct GateObservedBoundary {
    waiting: mpsc::Sender<()>,
}

impl ScanBoundary for GateObservedBoundary {
    fn scan_gate_waiting(&self) {
        let _ = self.waiting.send(());
    }
}

impl RepairScanner for RecordingScanner {
    fn scan_direct(&self, request: ScanRequest, _cancel: Arc<AtomicBool>) -> ScanEvent {
        self.requests.lock().unwrap().push(request);
        self.result
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| ScanEvent::Failed("unexpected direct scan".to_owned()))
    }
}

fn entry(path: &Path, mode: Mode, category: Category) -> Entry {
    Entry {
        full_path: path.to_path_buf(),
        file_name: path.file_name().unwrap().to_os_string(),
        extension: path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        parent_folder: path.parent().unwrap().to_path_buf(),
        drive: drive_root(path),
        size_bytes: 17,
        modified_timestamp: 1_700_000_000,
        category,
        mode,
    }
}

fn scan_result(mode: Mode, entries: Vec<Entry>, verified: Vec<PathBuf>) -> ScanResult {
    ScanResult {
        mode,
        entries,
        verified_directories: verified,
        unverified_paths: Vec::new(),
        warnings: Vec::new(),
    }
}

fn seed(index: &mut Index, result: ScanResult) {
    index.reconcile(result).unwrap();
}

fn indexed_paths(index: &Index, mode: Mode) -> Vec<PathBuf> {
    let mut filter = QueryFilter::new(mode);
    filter.limit = 1000;
    let mut paths: Vec<_> = index
        .query(filter)
        .unwrap()
        .entries
        .into_iter()
        .map(|entry| entry.full_path)
        .collect();
    paths.sort();
    paths
}

fn dependencies(
    filesystem: Arc<StubFileSystem>,
    launcher: Arc<RecordingLauncher>,
    scanner: Arc<RecordingScanner>,
) -> RepairDependencies {
    RepairDependencies::new(filesystem, launcher, scanner)
}

fn run_repair(
    database: &Path,
    request: RepairRequest,
    dependencies: &RepairDependencies,
) -> RepairOutcome {
    execute_repair(
        request,
        database,
        Arc::new(AtomicBool::new(false)),
        dependencies,
    )
}

#[test]
fn existing_file_launches_the_indexed_lossless_path_exactly_once() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let original_parent = directory.path().join("Photos");
    let original = original_parent.join("Original.JPG");
    let requested = directory.path().join("PHOTOS").join("original.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&original, Mode::Media, Category::Image)],
            vec![original_parent],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![(
        original.clone(),
        MetadataResponse::Kind(PathKind::File),
    )]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, requested),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_eq!(
        outcome,
        RepairOutcome::Launched {
            action: RepairAction::OpenFile,
            path: original.clone(),
        }
    );
    assert_eq!(launcher.calls(), vec![original]);
    assert!(scanner.requests().is_empty());
}

#[test]
fn missing_file_with_existing_parent_refreshes_only_direct_active_mode_entries() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Photos");
    let stale = parent.join("gone.jpg");
    let fresh = parent.join("fresh.jpg");
    let nested = parent.join("nested").join("keep.png");
    let document = parent.join("notes.txt");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![
                entry(&stale, Mode::Media, Category::Image),
                entry(&nested, Mode::Media, Category::Image),
            ],
            vec![parent.clone(), nested.parent().unwrap().to_path_buf()],
        ),
    );
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&document, Mode::Docs, Category::Document)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            stale.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::returning(ScanEvent::Finished(
        scan_result(
            Mode::Media,
            vec![entry(&fresh, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    )));
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, stale.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    match outcome {
        RepairOutcome::ParentRefreshed {
            parent: refreshed,
            missing_file,
            missing_file_removed,
            ..
        } => {
            assert_eq!(refreshed, parent.clone());
            assert_eq!(missing_file, stale);
            assert!(missing_file_removed);
        }
        other => panic!("expected ParentRefreshed, got {other:?}"),
    }
    assert_eq!(
        scanner.requests(),
        vec![ScanRequest {
            mode: Mode::Media,
            scopes: vec![ScanScope::Direct(parent.clone())],
        }]
    );
    assert!(launcher.calls().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(
        indexed_paths(&index, Mode::Media),
        sorted(vec![fresh, nested])
    );
    assert_eq!(indexed_paths(&index, Mode::Docs), vec![document]);
}

#[test]
fn parent_refresh_does_not_confirm_a_reappearing_or_unverified_file_as_missing() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Photos");
    let stale = parent.join("gone.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&stale, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, stale.clone()),
        &dependencies(
            Arc::new(StubFileSystem::with(vec![
                (
                    stale.clone(),
                    MetadataResponse::Error(io::ErrorKind::NotFound),
                ),
                (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
            ])),
            Arc::new(RecordingLauncher::default()),
            Arc::new(RecordingScanner::returning(ScanEvent::Finished(
                scan_result(
                    Mode::Media,
                    vec![entry(&stale, Mode::Media, Category::Image)],
                    vec![parent.clone()],
                ),
            ))),
        ),
    );
    assert!(matches!(
        outcome,
        RepairOutcome::ParentRefreshed {
            missing_file_removed: false,
            ..
        }
    ));

    let mut unverified_result = scan_result(Mode::Media, Vec::new(), vec![parent.clone()]);
    unverified_result.unverified_paths.push(stale.clone());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, stale.clone()),
        &dependencies(
            Arc::new(StubFileSystem::with(vec![
                (
                    stale.clone(),
                    MetadataResponse::Error(io::ErrorKind::NotFound),
                ),
                (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
            ])),
            Arc::new(RecordingLauncher::default()),
            Arc::new(RecordingScanner::returning(ScanEvent::Finished(
                unverified_result,
            ))),
        ),
    );
    assert!(matches!(
        outcome,
        RepairOutcome::ParentRefreshed {
            missing_file_removed: false,
            ..
        }
    ));
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![stale]);
}

#[test]
fn out_of_scope_unverified_scan_result_preserves_the_index() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Photos");
    let stale = parent.join("gone.jpg");
    let fresh = parent.join("fresh.jpg");
    let outside = directory.path().join("Elsewhere").join("blocked.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&stale, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            stale.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let mut invalid = scan_result(
        Mode::Media,
        vec![entry(&fresh, Mode::Media, Category::Image)],
        vec![parent],
    );
    invalid.unverified_paths.push(outside);
    let scanner = Arc::new(RecordingScanner::returning(ScanEvent::Finished(invalid)));
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, stale.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "unverified");
    assert!(launcher.calls().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![stale]);
}

#[test]
fn entry_overlapping_an_unverified_path_preserves_the_index() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Photos");
    let stale = parent.join("gone.jpg");
    let uncertain = parent.join("uncertain.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&stale, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            stale.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let mut invalid = scan_result(
        Mode::Media,
        vec![entry(&uncertain, Mode::Media, Category::Image)],
        vec![parent],
    );
    invalid.unverified_paths.push(uncertain);
    let scanner = Arc::new(RecordingScanner::returning(ScanEvent::Finished(invalid)));
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, stale.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "overlaps");
    assert!(launcher.calls().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![stale]);
}

#[test]
fn repair_holds_the_scan_gate_while_the_injected_scanner_runs() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Photos");
    fs::create_dir_all(&parent).unwrap();
    let stale = parent.join("gone.jpg");
    let fresh = parent.join("fresh.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&stale, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            stale.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let (entered_sender, entered_receiver) = mpsc::channel();
    let barrier = Arc::new(ScannerBarrier::new(entered_sender));
    let scanner = Arc::new(BlockingScanner::returning(
        Arc::clone(&barrier),
        ScanEvent::Finished(scan_result(
            Mode::Media,
            vec![entry(&fresh, Mode::Media, Category::Image)],
            vec![parent.clone()],
        )),
    ));
    let dependencies = RepairDependencies::new(filesystem, launcher, scanner);
    let repair_database = database.clone();
    let repair_parent = parent.clone();
    let repair = std::thread::spawn(move || {
        execute_repair(
            RepairRequest::open_file(Mode::Media, stale),
            repair_database,
            Arc::new(AtomicBool::new(false)),
            &dependencies,
        )
    });
    entered_receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("repair scanner was not entered");

    let (waiting_sender, waiting_receiver) = mpsc::channel();
    let (scan_sender, scan_receiver) = mpsc::channel();
    let scan = spawn_scan_with_boundary(
        ScanRequest {
            mode: Mode::Media,
            scopes: vec![ScanScope::Direct(repair_parent)],
        },
        scan_sender,
        Arc::new(AtomicBool::new(false)),
        Arc::new(GateObservedBoundary {
            waiting: waiting_sender,
        }),
    );
    let scan_waited = waiting_receiver.recv_timeout(Duration::from_secs(5));
    barrier.release();

    let repair_outcome = repair.join().unwrap();
    let scan_events: Vec<_> = scan_receiver.iter().collect();
    scan.join().unwrap();

    assert!(
        scan_waited.is_ok(),
        "concurrent scan entered while repair held the scan gate"
    );
    assert!(matches!(
        repair_outcome,
        RepairOutcome::ParentRefreshed { .. }
    ));
    assert!(!scan_events.is_empty());
}

#[test]
fn verified_missing_parent_removes_its_subtree_in_both_modes_only() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let missing_parent = directory.path().join("Gone");
    let selected = missing_parent.join("gone.jpg");
    let nested = missing_parent.join("nested").join("keep.png");
    let document = missing_parent.join("report.pdf");
    let adjacent = directory.path().join("Gone-old");
    let adjacent_file = adjacent.join("keep.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![
                entry(&selected, Mode::Media, Category::Image),
                entry(&nested, Mode::Media, Category::Image),
                entry(&adjacent_file, Mode::Media, Category::Image),
            ],
            vec![
                missing_parent.clone(),
                nested.parent().unwrap().to_path_buf(),
                adjacent,
            ],
        ),
    );
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&document, Mode::Docs, Category::Document)],
            vec![missing_parent.clone()],
        ),
    );
    drop(index);

    let ancestor_chain = missing_parent_ancestor_chain(&missing_parent);
    let mut responses = vec![
        (
            selected.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (
            missing_parent.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
    ];
    responses.extend(directory_responses(&ancestor_chain));
    let filesystem = Arc::new(StubFileSystem::with(responses));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    match outcome {
        RepairOutcome::SubtreeRemoved {
            missing_folder,
            missing_file,
            report,
        } => {
            assert_eq!(missing_folder, missing_parent);
            assert_eq!(missing_file, selected);
            assert_eq!(report.removed, 3);
        }
        other => panic!("expected SubtreeRemoved, got {other:?}"),
    }
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let mut expected_calls = vec![selected, missing_parent.clone()];
    expected_calls.extend(ancestor_chain);
    expected_calls.push(missing_parent);
    assert_eq!(filesystem.calls(), expected_calls);
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![adjacent_file]);
    assert!(indexed_paths(&index, Mode::Docs).is_empty());
}

#[test]
fn inaccessible_parent_preserves_all_entries_and_returns_a_failure() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Protected");
    let selected = parent.join("blocked.jpg");
    let document = parent.join("keep.txt");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&selected, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&document, Mode::Docs, Category::Document)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            selected.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (
            parent.clone(),
            MetadataResponse::Error(io::ErrorKind::PermissionDenied),
        ),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "parent");
    assert_eq!(filesystem.calls(), vec![selected.clone(), parent]);
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![selected]);
    assert_eq!(indexed_paths(&index, Mode::Docs), vec![document]);
}

#[test]
fn disconnected_drive_preserves_all_entries_and_returns_a_failure() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let missing_parent = directory.path().join("Offline");
    let selected = missing_parent.join("missing.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&selected, Mode::Media, Category::Image)],
            vec![missing_parent.clone()],
        ),
    );
    drop(index);

    let drive = drive_root(&missing_parent);
    let ancestor_chain = missing_parent_ancestor_chain(&missing_parent);
    let mut responses = vec![
        (
            selected.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (
            missing_parent.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
    ];
    responses.extend(directory_responses(&ancestor_chain));
    responses.push((
        drive.clone(),
        MetadataResponse::Error(io::ErrorKind::NotFound),
    ));
    let filesystem = Arc::new(StubFileSystem::with(responses));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "drive");
    assert_eq!(filesystem.calls(), {
        let mut expected = vec![selected.clone(), missing_parent];
        expected.extend(ancestor_chain);
        expected
    });
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![selected]);
}

#[test]
fn intermediate_reparse_ancestor_preserves_the_missing_subtree() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let mount = directory.path().join("Redirected");
    let nearest_existing = mount.join("Existing");
    let missing_parent = nearest_existing.join("Gone");
    let selected = missing_parent.join("keep.jpg");
    let sibling = directory.path().join("Gone-old").join("keep.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![
                entry(&selected, Mode::Media, Category::Image),
                entry(&sibling, Mode::Media, Category::Image),
            ],
            vec![
                missing_parent.clone(),
                sibling.parent().unwrap().to_path_buf(),
            ],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            selected.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (
            missing_parent.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (
            nearest_existing.clone(),
            MetadataResponse::Kind(PathKind::Directory),
        ),
        (mount.clone(), MetadataResponse::Kind(PathKind::Other)),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "ancestor");
    assert_eq!(
        filesystem.calls(),
        vec![selected.clone(), missing_parent, nearest_existing, mount]
    );
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(
        indexed_paths(&index, Mode::Media),
        sorted(vec![selected, sibling])
    );
}

#[test]
fn replaced_parent_link_or_reparse_point_is_not_treated_as_missing() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Linked");
    let selected = parent.join("keep.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&selected, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (
            selected.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (parent.clone(), MetadataResponse::Kind(PathKind::Other)),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "non-folder");
    assert_eq!(filesystem.calls(), vec![selected.clone(), parent]);
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![selected]);
}

#[test]
fn cancellation_observed_after_drive_verification_preserves_the_subtree() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Gone");
    let selected = parent.join("keep.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&selected, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let drive = drive_root(&parent);
    let ancestor_chain = missing_parent_ancestor_chain(&parent);
    let cancel = Arc::new(AtomicBool::new(false));
    let mut responses = vec![
        (
            selected.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
        (
            parent.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
    ];
    responses.extend(directory_responses(&ancestor_chain));
    let filesystem =
        Arc::new(StubFileSystem::with(responses).cancel_when_metadata(&drive, Arc::clone(&cancel)));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = execute_repair(
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &database,
        cancel,
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert!(matches!(outcome, RepairOutcome::Cancelled { .. }));
    let mut expected_calls = vec![selected.clone(), parent];
    expected_calls.extend(ancestor_chain);
    assert_eq!(filesystem.calls(), expected_calls);
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![selected]);
}

#[test]
fn cancelled_action_preserves_a_missing_subtree_without_starting_repair() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Gone");
    let selected = parent.join("gone.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&selected, Mode::Media, Category::Image)],
            vec![parent],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::default());
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = execute_repair(
        RepairRequest::open_file(Mode::Media, selected.clone()),
        &database,
        Arc::new(AtomicBool::new(true)),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert!(matches!(outcome, RepairOutcome::Cancelled { .. }));
    assert!(filesystem.calls().is_empty());
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
    let index = Index::open(&database).unwrap();
    assert_eq!(indexed_paths(&index, Mode::Media), vec![selected]);
}

#[test]
fn containing_folder_uses_the_indexed_parent_and_reports_open_failures() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Original Folder");
    let indexed_file = parent.join("Report.PDF");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&indexed_file, Mode::Docs, Category::Document)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
        (indexed_file.clone(), MetadataResponse::Kind(PathKind::File)),
    ]));
    let launcher = Arc::new(RecordingLauncher::failing(io::ErrorKind::PermissionDenied));
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_containing_folder(Mode::Docs, indexed_file.clone()),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "launch");
    assert_eq!(launcher.select_calls(), vec![indexed_file]);
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
}

#[test]
fn containing_folder_opens_the_parent_when_the_file_is_gone() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Docs");
    let indexed_file = parent.join("gone.pdf");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&indexed_file, Mode::Docs, Category::Document)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (parent.clone(), MetadataResponse::Kind(PathKind::Directory)),
        (
            indexed_file.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_containing_folder(Mode::Docs, indexed_file),
        &dependencies(filesystem, Arc::clone(&launcher), scanner),
    );

    assert_eq!(
        outcome,
        RepairOutcome::Launched {
            action: RepairAction::OpenContainingFolder,
            path: parent.clone(),
        }
    );
    assert_eq!(launcher.calls(), vec![parent]);
    assert!(launcher.select_calls().is_empty());
}

#[test]
fn containing_folder_reports_file_metadata_errors_without_launching_parent() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Docs");
    let indexed_file = parent.join("report.pdf");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&indexed_file, Mode::Docs, Category::Document)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (parent, MetadataResponse::Kind(PathKind::Directory)),
        (
            indexed_file.clone(),
            MetadataResponse::Error(io::ErrorKind::PermissionDenied),
        ),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_containing_folder(Mode::Docs, indexed_file),
        &dependencies(filesystem, Arc::clone(&launcher), scanner),
    );

    assert_failure_mentions(&outcome, "could not be inspected");
    assert!(launcher.calls().is_empty());
    assert!(launcher.select_calls().is_empty());
}

#[test]
fn containing_folder_rejects_indexed_paths_that_are_no_longer_files() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Docs");
    let indexed_file = parent.join("report.pdf");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&indexed_file, Mode::Docs, Category::Document)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![
        (parent, MetadataResponse::Kind(PathKind::Directory)),
        (
            indexed_file.clone(),
            MetadataResponse::Kind(PathKind::Directory),
        ),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_containing_folder(Mode::Docs, indexed_file),
        &dependencies(filesystem, Arc::clone(&launcher), scanner),
    );

    assert_failure_mentions(&outcome, "no longer refers to a file");
    assert!(launcher.calls().is_empty());
    assert!(launcher.select_calls().is_empty());
}

fn seeded_single_file(directory: &Path) -> (PathBuf, PathBuf) {
    let database = directory.join("index.sqlite");
    let parent = directory.join("Docs");
    let file = parent.join("notes.xyz");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Docs,
            vec![entry(&file, Mode::Docs, Category::Document)],
            vec![parent],
        ),
    );
    (database, file)
}

#[test]
fn missing_association_falls_back_to_the_open_with_chooser() {
    let directory = tempfile::tempdir().unwrap();
    let (database, file) = seeded_single_file(directory.path());
    let filesystem = Arc::new(StubFileSystem::with(vec![(
        file.clone(),
        MetadataResponse::Kind(PathKind::File),
    )]));

    for code in [31, 1155, 0x8007_0483_u32 as i32] {
        let launcher = Arc::new(RecordingLauncher::open_failing_with_code(code));
        let outcome = run_repair(
            &database,
            RepairRequest::open_file(Mode::Docs, file.clone()),
            &dependencies(
                Arc::clone(&filesystem),
                Arc::clone(&launcher),
                Arc::new(RecordingScanner::unused()),
            ),
        );

        assert_eq!(
            outcome,
            RepairOutcome::OpenWithFallback { path: file.clone() }
        );
        assert!(outcome.to_string().contains("Open with"));
        assert_eq!(launcher.calls(), vec![file.clone()]);
        assert_eq!(launcher.open_with_calls(), vec![file.clone()]);
    }
}

#[test]
fn other_open_errors_do_not_start_the_open_with_chooser() {
    let directory = tempfile::tempdir().unwrap();
    let (database, file) = seeded_single_file(directory.path());
    let filesystem = Arc::new(StubFileSystem::with(vec![(
        file.clone(),
        MetadataResponse::Kind(PathKind::File),
    )]));
    // ERROR_ACCESS_DENIED
    let launcher = Arc::new(RecordingLauncher::open_failing_with_code(5));
    let outcome = run_repair(
        &database,
        RepairRequest::open_file(Mode::Docs, file.clone()),
        &dependencies(
            filesystem,
            Arc::clone(&launcher),
            Arc::new(RecordingScanner::unused()),
        ),
    );

    assert_failure_mentions(&outcome, "launch failed");
    assert_eq!(launcher.calls(), vec![file]);
    assert!(launcher.open_with_calls().is_empty());
}

#[test]
fn explicit_open_with_starts_only_the_chooser() {
    let directory = tempfile::tempdir().unwrap();
    let (database, file) = seeded_single_file(directory.path());
    let filesystem = Arc::new(StubFileSystem::with(vec![(
        file.clone(),
        MetadataResponse::Kind(PathKind::File),
    )]));
    let launcher = Arc::new(RecordingLauncher::default());
    let outcome = run_repair(
        &database,
        RepairRequest::open_with(Mode::Docs, file.clone()),
        &dependencies(
            filesystem,
            Arc::clone(&launcher),
            Arc::new(RecordingScanner::unused()),
        ),
    );

    assert_eq!(
        outcome,
        RepairOutcome::Launched {
            action: RepairAction::OpenWith,
            path: file.clone(),
        }
    );
    assert!(launcher.calls().is_empty());
    assert_eq!(launcher.open_with_calls(), vec![file]);
}

#[test]
fn explicit_open_with_failure_is_reported() {
    let directory = tempfile::tempdir().unwrap();
    let (database, file) = seeded_single_file(directory.path());
    let filesystem = Arc::new(StubFileSystem::with(vec![(
        file.clone(),
        MetadataResponse::Kind(PathKind::File),
    )]));
    let launcher = Arc::new(RecordingLauncher::failing(io::ErrorKind::NotFound));
    let outcome = run_repair(
        &database,
        RepairRequest::open_with(Mode::Docs, file),
        &dependencies(
            filesystem,
            Arc::clone(&launcher),
            Arc::new(RecordingScanner::unused()),
        ),
    );

    assert_failure_mentions(&outcome, "Open with");
}

#[test]
fn open_folder_launches_only_existing_directories_without_an_index_entry() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let folder = directory.path().join("Unindexed Folder");
    let file = directory.path().join("file.txt");
    let missing = directory.path().join("Missing");
    let filesystem = Arc::new(StubFileSystem::with(vec![
        (folder.clone(), MetadataResponse::Kind(PathKind::Directory)),
        (file.clone(), MetadataResponse::Kind(PathKind::File)),
        (
            missing.clone(),
            MetadataResponse::Error(io::ErrorKind::NotFound),
        ),
    ]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let dependencies = dependencies(filesystem, Arc::clone(&launcher), Arc::clone(&scanner));

    let outcome = run_repair(
        &database,
        RepairRequest::open_folder(Mode::Media, folder.clone()),
        &dependencies,
    );
    assert_eq!(
        outcome,
        RepairOutcome::Launched {
            action: RepairAction::OpenFolder,
            path: folder.clone(),
        }
    );

    let outcome = run_repair(
        &database,
        RepairRequest::open_folder(Mode::Media, file),
        &dependencies,
    );
    assert_failure_mentions(&outcome, "not a folder");

    let outcome = run_repair(
        &database,
        RepairRequest::open_folder(Mode::Media, missing),
        &dependencies,
    );
    assert_failure_mentions(&outcome, "missing");

    assert_eq!(launcher.calls(), vec![folder]);
    assert!(scanner.requests().is_empty());
}

#[test]
fn missing_containing_folder_returns_a_clear_failure_without_launching() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let parent = directory.path().join("Removed");
    let indexed_file = parent.join("photo.jpg");
    let mut index = Index::open(&database).unwrap();
    seed(
        &mut index,
        scan_result(
            Mode::Media,
            vec![entry(&indexed_file, Mode::Media, Category::Image)],
            vec![parent.clone()],
        ),
    );
    drop(index);

    let filesystem = Arc::new(StubFileSystem::with(vec![(
        parent.clone(),
        MetadataResponse::Error(io::ErrorKind::NotFound),
    )]));
    let launcher = Arc::new(RecordingLauncher::default());
    let scanner = Arc::new(RecordingScanner::unused());
    let outcome = run_repair(
        &database,
        RepairRequest::open_containing_folder(Mode::Media, indexed_file),
        &dependencies(
            Arc::clone(&filesystem),
            Arc::clone(&launcher),
            Arc::clone(&scanner),
        ),
    );

    assert_failure_mentions(&outcome, "containing folder");
    assert!(launcher.calls().is_empty());
    assert!(scanner.requests().is_empty());
}

fn sorted(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort();
    paths
}

fn missing_parent_ancestor_chain(missing_parent: &Path) -> Vec<PathBuf> {
    let drive = drive_root(missing_parent);
    let mut ancestor = missing_parent
        .parent()
        .expect("missing parent has a lexical parent")
        .to_path_buf();
    let mut chain = Vec::new();
    loop {
        chain.push(ancestor.clone());
        match compare_paths(&ancestor, &drive) {
            PathRelation::Equal => break,
            PathRelation::Descendant => {
                ancestor = ancestor
                    .parent()
                    .expect("lexical descendant reaches the drive")
                    .to_path_buf();
            }
            relation => panic!("unexpected ancestor/drive relation: {relation:?}"),
        }
    }
    chain
}

fn directory_responses(paths: &[PathBuf]) -> Vec<(PathBuf, MetadataResponse)> {
    paths
        .iter()
        .cloned()
        .map(|path| (path, MetadataResponse::Kind(PathKind::Directory)))
        .collect()
}

fn assert_failure_mentions(outcome: &RepairOutcome, expected: &str) {
    match outcome {
        RepairOutcome::Failed { message, .. } => assert!(
            message
                .to_ascii_lowercase()
                .contains(&expected.to_ascii_lowercase()),
            "expected failure mentioning {expected:?}, got {message:?}"
        ),
        other => panic!("expected Failed, got {other:?}"),
    }
}
