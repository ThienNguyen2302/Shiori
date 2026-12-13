use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use shiori::index::{Index, QueryFilter};
use shiori::paths::drive_root;
use shiori::scanner::{
    execute_scan, spawn_scan, spawn_scan_and_reconcile, spawn_scan_and_reconcile_with_boundary,
    spawn_scan_with_boundary, Mode, ScanBoundary, ScanEvent, ScanRequest, ScanResult, ScanScope,
};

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

const MIXED_CASE_EXCLUDED_DIRECTORIES: [&str; 8] = [
    "wInDoWs",
    "pRoGrAm FiLeS",
    "PrOgRaM fIlEs (X86)",
    "aPpDaTa",
    "$rEcYcLe.BiN",
    "sYsTeM vOlUmE iNfOrMaTiOn",
    ".GiT",
    "NoDe_MoDuLeS",
];

#[derive(Default)]
struct TestBoundary {
    denied_directories: Vec<PathBuf>,
    failing_files: Vec<PathBuf>,
    unavailable_drives: Vec<PathBuf>,
    cancel_on_visit: Option<Arc<AtomicBool>>,
    cancel_at_commit: Option<Arc<AtomicBool>>,
    commit_checkpoint: Option<mpsc::Sender<()>>,
    visited_directories: Option<Arc<Mutex<Vec<PathBuf>>>>,
    progress_time_elapsed: Option<bool>,
    gate_waiting: Option<mpsc::Sender<()>>,
    block_visit: Option<Arc<VisitBarrier>>,
}

struct VisitBarrier {
    directory: PathBuf,
    entered: mpsc::Sender<()>,
    released: Mutex<bool>,
    release: Condvar,
}

impl VisitBarrier {
    fn new(directory: PathBuf, entered: mpsc::Sender<()>) -> Self {
        Self {
            directory,
            entered,
            released: Mutex::new(false),
            release: Condvar::new(),
        }
    }

    fn release(&self) {
        let mut released = self.released.lock().unwrap();
        *released = true;
        self.release.notify_all();
    }
}

impl ScanBoundary for TestBoundary {
    fn child_directory_allowed(&self, directory: &Path) -> io::Result<()> {
        if self
            .denied_directories
            .iter()
            .any(|denied| denied == directory)
        {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "access denied",
            ))
        } else {
            Ok(())
        }
    }

    fn file_metadata(&self, path: &Path) -> io::Result<fs::Metadata> {
        if self.failing_files.iter().any(|failing| failing == path) {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "metadata denied",
            ))
        } else {
            fs::metadata(path)
        }
    }

    fn drive_available(&self, drive: &Path) -> bool {
        !self
            .unavailable_drives
            .iter()
            .any(|unavailable| unavailable == drive)
    }

    fn directory_visited(&self, directory: &Path) {
        if let Some(visited) = &self.visited_directories {
            visited.lock().unwrap().push(directory.to_path_buf());
        }
        if let Some(barrier) = &self.block_visit {
            if directory == barrier.directory {
                let _ = barrier.entered.send(());
                let mut released = barrier.released.lock().unwrap();
                while !*released {
                    released = barrier.release.wait(released).unwrap();
                }
            }
        }
        if let Some(cancel) = &self.cancel_on_visit {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    fn progress_interval_elapsed(&self, elapsed: Duration) -> bool {
        self.progress_time_elapsed
            .unwrap_or_else(|| elapsed >= Duration::from_millis(200))
    }

    fn scan_gate_waiting(&self) {
        if let Some(waiting) = &self.gate_waiting {
            let _ = waiting.send(());
        }
    }

    fn before_reconcile_commit(&self) {
        if let Some(cancel) = &self.cancel_at_commit {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(checkpoint) = &self.commit_checkpoint {
            let _ = checkpoint.send(());
        }
    }
}

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"metadata only").unwrap();
}

fn build_fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("a.jpg"));
    touch(&root.join("notes.txt"));
    touch(&root.join("ignored.bin"));
    touch(&root.join("sub").join("clip.mp4"));
    touch(&root.join("sub").join("deeper").join("still.png"));
    touch(&root.join("sub").join("deeper").join("report.pdf"));
    for name in EXCLUDED_DIRECTORIES {
        touch(&root.join(name).join("inside.jpg"));
        touch(&root.join(name).join("inside.txt"));
    }
    (dir, root)
}

fn media_request(scopes: Vec<ScanScope>) -> ScanRequest {
    ScanRequest {
        mode: Mode::Media,
        scopes,
    }
}

fn docs_request(scopes: Vec<ScanScope>) -> ScanRequest {
    ScanRequest {
        mode: Mode::Docs,
        scopes,
    }
}

fn run(request: &ScanRequest, boundary: TestBoundary) -> ScanEvent {
    execute_scan(
        request,
        Arc::new(AtomicBool::new(false)),
        Arc::new(boundary),
        &mut |_: u64, _: &Path| {},
    )
}

fn expect_finished(event: ScanEvent) -> ScanResult {
    match event {
        ScanEvent::Finished(result) => result,
        other => panic!("expected Finished, got {other:?}"),
    }
}

fn sorted(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut paths = paths;
    paths.sort();
    paths
}

fn entry_paths(result: &ScanResult) -> Vec<PathBuf> {
    sorted(
        result
            .entries
            .iter()
            .map(|entry| entry.full_path.clone())
            .collect(),
    )
}

fn index_paths(index: &Index, mode: Mode) -> Vec<PathBuf> {
    let mut filter = QueryFilter::new(mode);
    filter.limit = 1000;
    let page = index.query(filter).unwrap();
    sorted(
        page.entries
            .into_iter()
            .map(|entry| entry.full_path)
            .collect(),
    )
}

#[test]
fn recursive_scans_return_only_their_mode_and_skip_excluded_directories() {
    let (_dir, root) = build_fixture();
    let visited = Arc::new(Mutex::new(Vec::new()));

    let media = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary {
            visited_directories: Some(Arc::clone(&visited)),
            ..TestBoundary::default()
        },
    ));
    assert_eq!(
        entry_paths(&media),
        sorted(vec![
            root.join("a.jpg"),
            root.join("sub").join("clip.mp4"),
            root.join("sub").join("deeper").join("still.png"),
        ])
    );
    assert!(media.entries.iter().all(|entry| entry.mode == Mode::Media));
    assert_eq!(
        sorted(media.verified_directories.clone()),
        sorted(vec![
            root.clone(),
            root.join("sub"),
            root.join("sub").join("deeper"),
        ])
    );
    assert_eq!(
        sorted(media.unverified_paths.clone()),
        sorted(
            EXCLUDED_DIRECTORIES
                .iter()
                .map(|name| root.join(name))
                .collect()
        )
    );
    assert!(media.warnings.is_empty());
    for name in EXCLUDED_DIRECTORIES {
        assert!(
            !visited.lock().unwrap().contains(&root.join(name)),
            "excluded directory {name} was entered"
        );
    }

    let docs = expect_finished(run(
        &docs_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary::default(),
    ));
    assert_eq!(
        entry_paths(&docs),
        sorted(vec![
            root.join("notes.txt"),
            root.join("sub").join("deeper").join("report.pdf"),
        ])
    );
    assert!(docs.entries.iter().all(|entry| entry.mode == Mode::Docs));
}

#[test]
fn mixed_case_excluded_directory_names_are_not_entered() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("visible.jpg"));
    for name in MIXED_CASE_EXCLUDED_DIRECTORIES {
        touch(&root.join(name).join("inside.jpg"));
        touch(&root.join(name).join("inside.txt"));
    }
    let visited = Arc::new(Mutex::new(Vec::new()));

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary {
            visited_directories: Some(Arc::clone(&visited)),
            ..TestBoundary::default()
        },
    ));

    assert_eq!(entry_paths(&result), vec![root.join("visible.jpg")]);
    assert_eq!(
        sorted(result.unverified_paths),
        sorted(
            MIXED_CASE_EXCLUDED_DIRECTORIES
                .iter()
                .map(|name| root.join(name))
                .collect()
        )
    );
    for name in MIXED_CASE_EXCLUDED_DIRECTORIES {
        assert!(
            !visited.lock().unwrap().contains(&root.join(name)),
            "mixed-case excluded directory {name} was entered"
        );
    }
}

#[test]
fn direct_scan_includes_only_immediate_files() {
    let (_dir, root) = build_fixture();

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Direct(root.clone())]),
        TestBoundary::default(),
    ));

    assert_eq!(entry_paths(&result), vec![root.join("a.jpg")]);
    assert_eq!(result.verified_directories, vec![root]);
}

#[test]
fn direct_reconciliation_preserves_descendant_entries() {
    let (dir, root) = build_fixture();
    let mut index = Index::open(dir.path().join("index.sqlite")).unwrap();
    let request = media_request(vec![ScanScope::Recursive(root.clone())]);
    index
        .reconcile(expect_finished(run(&request, TestBoundary::default())))
        .unwrap();
    fs::remove_file(root.join("a.jpg")).unwrap();
    touch(&root.join("replacement.jpg"));

    let direct = expect_finished(run(
        &media_request(vec![ScanScope::Direct(root.clone())]),
        TestBoundary::default(),
    ));
    index.reconcile(direct).unwrap();

    assert_eq!(
        index_paths(&index, Mode::Media),
        sorted(vec![
            root.join("replacement.jpg"),
            root.join("sub").join("clip.mp4"),
            root.join("sub").join("deeper").join("still.png"),
        ])
    );
}

#[test]
fn recursive_scan_does_not_follow_directory_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    let outside = dir.path().join("outside");
    touch(&root.join("visible.jpg"));
    touch(&outside.join("hidden.jpg"));
    let link = root.join("linked");
    if !create_directory_link(&outside, &link) {
        eprintln!("skipped: could not create a directory link or junction fixture");
        return;
    }

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary::default(),
    ));

    assert_eq!(entry_paths(&result), vec![root.join("visible.jpg")]);
    assert!(!result.verified_directories.contains(&link));
    assert!(result.unverified_paths.contains(&link));
}

#[test]
fn recursive_scan_does_not_follow_a_directory_link_scope_root() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    touch(&target.join("hidden.jpg"));
    let link = dir.path().join("linked-root");
    if !create_directory_link(&target, &link) {
        eprintln!("skipped: could not create a directory link or junction fixture");
        return;
    }

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(link.clone())]),
        TestBoundary::default(),
    ));

    assert!(result.entries.is_empty());
    assert!(result.verified_directories.is_empty());
    assert!(result.unverified_paths.contains(&link));
}

#[cfg(windows)]
fn create_directory_link(target: &Path, link: &Path) -> bool {
    let junction = std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    (junction && link.exists()) || std::os::windows::fs::symlink_dir(target, link).is_ok()
}

#[cfg(unix)]
fn create_directory_link(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(not(any(windows, unix)))]
fn create_directory_link(_target: &Path, _link: &Path) -> bool {
    false
}

#[test]
fn cancellation_returns_cancelled_and_leaves_live_index_untouched() {
    let (dir, root) = build_fixture();
    let database = dir.path().join("index.sqlite");
    let mut index = Index::open(&database).unwrap();
    let first = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary::default(),
    ));
    let before = entry_paths(&first);
    index.reconcile(first).unwrap();

    fs::remove_file(root.join("a.jpg")).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let boundary = TestBoundary {
        cancel_on_visit: Some(Arc::clone(&cancel)),
        ..TestBoundary::default()
    };
    let event = execute_scan(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        Arc::clone(&cancel),
        Arc::new(boundary),
        &mut |_: u64, _: &Path| {},
    );

    assert_eq!(event, ScanEvent::Cancelled);
    assert_eq!(index_paths(&index, Mode::Media), before);
}

#[test]
fn inaccessible_directory_keeps_indexed_entries_and_warns() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("a.jpg"));
    touch(&root.join("locked").join("secret.jpg"));
    let mut index = Index::open(dir.path().join("index.sqlite")).unwrap();
    let request = media_request(vec![ScanScope::Recursive(root.clone())]);

    index
        .reconcile(expect_finished(run(&request, TestBoundary::default())))
        .unwrap();

    let boundary = TestBoundary {
        denied_directories: vec![root.join("locked")],
        ..TestBoundary::default()
    };
    let partial = expect_finished(run(&request, boundary));

    assert_eq!(entry_paths(&partial), vec![root.join("a.jpg")]);
    assert!(partial.unverified_paths.contains(&root.join("locked")));
    assert!(!partial.verified_directories.contains(&root.join("locked")));
    assert!(!partial.warnings.is_empty());

    index.reconcile(partial).unwrap();
    assert_eq!(
        index_paths(&index, Mode::Media),
        sorted(vec![
            root.join("a.jpg"),
            root.join("locked").join("secret.jpg")
        ])
    );
}

#[test]
fn unreadable_file_metadata_is_unverified_not_fabricated() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("good.jpg"));
    touch(&root.join("bad.jpg"));
    let boundary = TestBoundary {
        failing_files: vec![root.join("bad.jpg")],
        ..TestBoundary::default()
    };

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        boundary,
    ));

    assert_eq!(entry_paths(&result), vec![root.join("good.jpg")]);
    assert!(result.unverified_paths.contains(&root.join("bad.jpg")));
    assert!(!result.warnings.is_empty());
}

#[test]
fn unavailable_drive_is_reported_unverified_instead_of_empty() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("a.jpg"));
    let boundary = TestBoundary {
        unavailable_drives: vec![drive_root(&root)],
        ..TestBoundary::default()
    };

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        boundary,
    ));

    assert!(result.entries.is_empty());
    assert!(result.verified_directories.is_empty());
    assert_eq!(result.unverified_paths, vec![root]);
    assert!(!result.warnings.is_empty());
}

#[test]
fn unavailable_drive_preserves_previously_indexed_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("a.jpg"));
    let request = media_request(vec![ScanScope::Recursive(root.clone())]);
    let mut index = Index::open(dir.path().join("index.sqlite")).unwrap();
    index
        .reconcile(expect_finished(run(&request, TestBoundary::default())))
        .unwrap();
    fs::remove_file(root.join("a.jpg")).unwrap();
    let boundary = TestBoundary {
        unavailable_drives: vec![drive_root(&root)],
        ..TestBoundary::default()
    };

    index
        .reconcile(expect_finished(run(&request, boundary)))
        .unwrap();

    assert_eq!(index_paths(&index, Mode::Media), vec![root.join("a.jpg")]);
}

#[test]
fn overlapping_scopes_are_deduplicated() {
    let (_dir, root) = build_fixture();
    let mut scopes = vec![
        ScanScope::Recursive(root.clone()),
        ScanScope::Recursive(root.join("sub")),
    ];
    #[cfg(windows)]
    scopes.push(ScanScope::Recursive(root.join("SUB")));

    let result = expect_finished(run(&media_request(scopes), TestBoundary::default()));

    assert_eq!(result.entries.len(), 3);
    assert_eq!(result.verified_directories.len(), 3);
}

#[cfg(unix)]
#[test]
fn non_unicode_file_names_are_kept_losslessly() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    fs::create_dir_all(&root).unwrap();
    let file_name = OsString::from_vec(vec![b'p', b'h', 0xff, b't', b'o', b'.', b'j', b'p', b'g']);
    let path = root.join(&file_name);
    fs::write(&path, b"metadata only").unwrap();

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root)]),
        TestBoundary::default(),
    ));

    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].full_path, path);
    assert_eq!(result.entries[0].file_name, file_name);
}

#[test]
fn relative_scope_root_fails_without_traversal() {
    let request = media_request(vec![ScanScope::Recursive(PathBuf::from("relative"))]);

    assert!(matches!(
        run(&request, TestBoundary::default()),
        ScanEvent::Failed(_)
    ));
}

#[test]
fn parent_components_make_a_scope_unverified_and_preserve_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    touch(&root.join("a.jpg"));
    let ambiguous = root.join("child").join("..");
    let request = media_request(vec![ScanScope::Recursive(ambiguous.clone())]);
    let mut index = Index::open(dir.path().join("index.sqlite")).unwrap();
    index
        .reconcile(expect_finished(run(
            &media_request(vec![ScanScope::Recursive(root.clone())]),
            TestBoundary::default(),
        )))
        .unwrap();

    let result = expect_finished(run(&request, TestBoundary::default()));

    assert!(result.entries.is_empty());
    assert!(result.verified_directories.is_empty());
    assert_eq!(result.unverified_paths, vec![ambiguous]);
    assert!(!result.warnings.is_empty());
    index.reconcile(result).unwrap();
    assert_eq!(index_paths(&index, Mode::Media), vec![root.join("a.jpg")]);
}

#[test]
fn progress_reports_count_and_current_directory_without_per_entry_flooding() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    fs::create_dir_all(&root).unwrap();
    for index in 0..501 {
        fs::write(root.join(format!("ignored-{index}.bin")), b"metadata only").unwrap();
    }
    let mut progress = Vec::new();
    let boundary = TestBoundary {
        progress_time_elapsed: Some(false),
        ..TestBoundary::default()
    };

    let result = execute_scan(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        Arc::new(AtomicBool::new(false)),
        Arc::new(boundary),
        &mut |count: u64, directory: &Path| progress.push((count, directory.to_path_buf())),
    );

    assert!(matches!(result, ScanEvent::Finished(_)));
    assert_eq!(
        progress.iter().map(|(count, _)| *count).collect::<Vec<_>>(),
        vec![1, 500, 502],
        "a per-entry emitter would report every scanned item"
    );
    assert!(progress.len() < 10);
    assert_eq!(progress.first().unwrap().0, 1);
    assert_eq!(progress.last().unwrap().0, 502);
    assert!(progress.iter().all(|(_, directory)| directory == &root));
}

#[test]
fn spawned_scan_sends_finished_and_ends_worker() {
    let (_dir, root) = build_fixture();
    let (sender, receiver) = mpsc::channel();
    let handle = spawn_scan(
        media_request(vec![ScanScope::Recursive(root.clone())]),
        sender,
        Arc::new(AtomicBool::new(false)),
    );

    let events: Vec<ScanEvent> = receiver.iter().collect();
    handle.join().unwrap();

    match events.last() {
        Some(ScanEvent::Finished(result)) => assert_eq!(entry_paths(result).len(), 3),
        other => panic!("expected final Finished event, got {other:?}"),
    }
}

#[test]
fn spawned_scan_sends_cancelled_as_its_terminal_event() {
    let (_dir, root) = build_fixture();
    let (sender, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(true));
    let handle = spawn_scan(
        media_request(vec![ScanScope::Recursive(root)]),
        sender,
        cancel,
    );

    let events: Vec<ScanEvent> = receiver.iter().collect();
    handle.join().unwrap();

    assert_eq!(events, vec![ScanEvent::Cancelled]);
}

#[test]
fn spawned_scan_sends_failed_as_its_terminal_event() {
    let (sender, receiver) = mpsc::channel();
    let handle = spawn_scan(
        media_request(vec![ScanScope::Recursive(PathBuf::from("relative"))]),
        sender,
        Arc::new(AtomicBool::new(false)),
    );

    let events: Vec<ScanEvent> = receiver.iter().collect();
    handle.join().unwrap();

    assert_eq!(events.len(), 1);
    assert!(matches!(events.last(), Some(ScanEvent::Failed(_))));
}

#[test]
fn spawned_scans_wait_at_the_global_gate() {
    let dir = tempfile::tempdir().unwrap();
    let first_root = dir.path().join("first");
    let second_root = dir.path().join("second");
    touch(&first_root.join("first.jpg"));
    touch(&second_root.join("second.jpg"));
    let (entered_sender, entered_receiver) = mpsc::channel();
    let barrier = Arc::new(VisitBarrier::new(first_root.clone(), entered_sender));
    let first_boundary = TestBoundary {
        block_visit: Some(Arc::clone(&barrier)),
        ..TestBoundary::default()
    };
    let second_visits = Arc::new(Mutex::new(Vec::new()));
    let (waiting_sender, waiting_receiver) = mpsc::channel();
    let second_boundary = TestBoundary {
        visited_directories: Some(Arc::clone(&second_visits)),
        gate_waiting: Some(waiting_sender),
        ..TestBoundary::default()
    };
    let (first_sender, first_receiver) = mpsc::channel();
    let (second_sender, second_receiver) = mpsc::channel();

    let first = spawn_scan_with_boundary(
        media_request(vec![ScanScope::Recursive(first_root)]),
        first_sender,
        Arc::new(AtomicBool::new(false)),
        Arc::new(first_boundary),
    );
    entered_receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap();

    let second = spawn_scan_with_boundary(
        media_request(vec![ScanScope::Recursive(second_root.clone())]),
        second_sender,
        Arc::new(AtomicBool::new(false)),
        Arc::new(second_boundary),
    );
    waiting_receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    assert!(
        second_visits.lock().unwrap().is_empty(),
        "second worker entered traversal while the first worker held the scan gate"
    );

    barrier.release();
    let first_events: Vec<ScanEvent> = first_receiver.iter().collect();
    first.join().unwrap();
    let second_events: Vec<ScanEvent> = second_receiver.iter().collect();
    second.join().unwrap();

    assert!(matches!(first_events.last(), Some(ScanEvent::Finished(_))));
    assert!(matches!(second_events.last(), Some(ScanEvent::Finished(_))));
    assert!(
        second_visits.lock().unwrap().contains(&second_root),
        "second worker did not resume after the first left the scan gate"
    );
}

#[test]
fn spawned_scan_reconciles_before_finished_is_sent() {
    let (dir, root) = build_fixture();
    let database = dir.path().join("index.sqlite");
    let (sender, receiver) = mpsc::channel();
    let handle = spawn_scan_and_reconcile(
        media_request(vec![ScanScope::Recursive(root.clone())]),
        database.clone(),
        sender,
        Arc::new(AtomicBool::new(false)),
    );

    let events: Vec<ScanEvent> = receiver.iter().collect();
    handle.join().unwrap();

    assert!(matches!(events.last(), Some(ScanEvent::Finished(_))));
    let index = Index::open(database).unwrap();
    assert_eq!(index_paths(&index, Mode::Media).len(), 3);
}

#[test]
fn cancellation_at_reconcile_checkpoint_rolls_back_index_and_scan_state() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    let database = dir.path().join("index.sqlite");
    touch(&root.join("old.jpg"));
    let mut index = Index::open(&database).unwrap();
    let mut initial = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary::default(),
    ));
    initial.verified_directories.clear();
    index.reconcile(initial).unwrap();
    assert_eq!(index.scan_state(Mode::Media).unwrap(), None);
    assert_eq!(index_paths(&index, Mode::Media), vec![root.join("old.jpg")]);
    drop(index);

    fs::remove_file(root.join("old.jpg")).unwrap();
    touch(&root.join("new.jpg"));
    let cancel = Arc::new(AtomicBool::new(false));
    let (checkpoint_sender, checkpoint_receiver) = mpsc::channel();
    let boundary = TestBoundary {
        cancel_at_commit: Some(Arc::clone(&cancel)),
        commit_checkpoint: Some(checkpoint_sender),
        ..TestBoundary::default()
    };
    let (event_sender, event_receiver) = mpsc::channel();

    let handle = spawn_scan_and_reconcile_with_boundary(
        media_request(vec![ScanScope::Recursive(root.clone())]),
        database.clone(),
        event_sender,
        cancel,
        Arc::new(boundary),
    );
    checkpoint_receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    let events: Vec<ScanEvent> = event_receiver.iter().collect();
    handle.join().unwrap();

    assert_eq!(events.last(), Some(&ScanEvent::Cancelled));
    let index = Index::open(database).unwrap();
    assert_eq!(index_paths(&index, Mode::Media), vec![root.join("old.jpg")]);
    assert_eq!(index.scan_state(Mode::Media).unwrap(), None);
}

#[test]
fn missing_custom_root_warns_and_preserves_indexed_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scan");
    let database = dir.path().join("index.sqlite");
    touch(&root.join("keep.jpg"));
    let mut index = Index::open(&database).unwrap();
    index
        .reconcile(expect_finished(run(
            &media_request(vec![ScanScope::Recursive(root.clone())]),
            TestBoundary::default(),
        )))
        .unwrap();
    fs::remove_dir_all(&root).unwrap();

    let result = expect_finished(run(
        &media_request(vec![ScanScope::Recursive(root.clone())]),
        TestBoundary::default(),
    ));
    assert!(result.verified_directories.is_empty());
    assert!(result.unverified_paths.contains(&root));
    assert!(!result.warnings.is_empty());
    index.reconcile(result).unwrap();
    assert_eq!(
        index_paths(&index, Mode::Media),
        vec![root.join("keep.jpg")]
    );
}

#[test]
fn spawned_scan_cancellation_does_not_reconcile() {
    let (dir, root) = build_fixture();
    let database = dir.path().join("index.sqlite");
    let request = media_request(vec![ScanScope::Recursive(root.clone())]);
    let mut index = Index::open(&database).unwrap();
    index
        .reconcile(expect_finished(run(&request, TestBoundary::default())))
        .unwrap();
    drop(index);
    fs::remove_file(root.join("a.jpg")).unwrap();
    let (sender, receiver) = mpsc::channel();

    let handle = spawn_scan_and_reconcile(
        request,
        database.clone(),
        sender,
        Arc::new(AtomicBool::new(true)),
    );
    let events: Vec<ScanEvent> = receiver.iter().collect();
    handle.join().unwrap();

    assert_eq!(events, vec![ScanEvent::Cancelled]);
    let index = Index::open(database).unwrap();
    assert_eq!(index_paths(&index, Mode::Media).len(), 3);
}

#[test]
fn spawned_scan_surfaces_reconciliation_database_errors() {
    let (dir, root) = build_fixture();
    let blocker = dir.path().join("not-a-directory");
    fs::write(&blocker, b"file").unwrap();
    let (sender, receiver) = mpsc::channel();
    let handle = spawn_scan_and_reconcile(
        media_request(vec![ScanScope::Recursive(root)]),
        blocker.join("index.sqlite"),
        sender,
        Arc::new(AtomicBool::new(false)),
    );

    let events: Vec<ScanEvent> = receiver.iter().collect();
    handle.join().unwrap();

    match events.last() {
        Some(ScanEvent::Failed(message)) => assert!(message.contains("database")),
        other => panic!("expected final Failed event, got {other:?}"),
    }
}
