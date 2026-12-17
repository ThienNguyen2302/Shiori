use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::ffi::OsString;

use rusqlite::{params, Connection};
use shiori::index::{Index, IndexError, QueryFilter};
#[cfg(windows)]
use shiori::paths::ascii_fold_key;
use shiori::paths::{
    compare_paths, drive_root, encode_os_str, encode_path, path_key, PathRelation,
};
use shiori::scanner::{Category, Entry, Mode, ScanRequest, ScanResult, ScanScope};

fn drive_for(_path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/")
    }
}

fn entry(path: &Path, mode: Mode, category: Category, timestamp: i64) -> Entry {
    let parent_folder = path.parent().unwrap().to_path_buf();
    Entry {
        full_path: path.to_path_buf(),
        file_name: path.file_name().unwrap().to_os_string(),
        extension: path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        parent_folder,
        drive: drive_for(path),
        size_bytes: 17,
        modified_timestamp: timestamp,
        category,
        mode,
    }
}

#[test]
fn setup_settings_commit_atomically_when_consent_write_fails() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let selected_drive = drive_for(directory.path());
    Index::open(&database).unwrap();

    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER reject_setup_consent
             BEFORE INSERT ON settings
             WHEN NEW.key = 'consent_given'
             BEGIN
                 SELECT RAISE(ABORT, 'injected consent failure');
             END;",
        )
        .unwrap();
    drop(connection);

    let mut index = Index::open(&database).unwrap();
    assert!(index
        .set_consent_and_selected_drives(true, &[selected_drive])
        .is_err());
    assert!(!index.consent_given().unwrap());
    assert!(index.selected_drives().unwrap().is_empty());
}

fn scanned(mode: Mode, entries: Vec<Entry>, verified: Vec<PathBuf>) -> ScanResult {
    ScanResult {
        mode,
        entries,
        verified_directories: verified,
        unverified_paths: Vec::new(),
        warnings: Vec::new(),
    }
}

#[test]
fn persists_entries_settings_and_distinguishes_empty_scan_from_unscanned() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let media_file = directory.path().join("Media").join("Photo.JPG");
    let selected_drive = drive_for(&media_file);

    {
        let mut index = Index::open(&database).unwrap();
        assert!(!index.consent_given().unwrap());
        assert!(index.selected_drives().unwrap().is_empty());
        index
            .reconcile(scanned(
                Mode::Media,
                vec![entry(
                    &media_file,
                    Mode::Media,
                    Category::Image,
                    1_705_276_800,
                )],
                vec![media_file.parent().unwrap().to_path_buf()],
            ))
            .unwrap();
        assert!(index.scan_state(Mode::Docs).unwrap().is_none());
        assert_eq!(index.query(QueryFilter::new(Mode::Docs)).unwrap().total, 0);
        index.set_consent_given(true).unwrap();
        index
            .set_selected_drives(std::slice::from_ref(&selected_drive))
            .unwrap();
        index
            .reconcile(scanned(
                Mode::Docs,
                Vec::new(),
                vec![directory.path().to_path_buf()],
            ))
            .unwrap();
    }

    let index = Index::open(&database).unwrap();
    let result = index.query(QueryFilter::new(Mode::Media)).unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.entries[0].full_path, media_file);
    assert!(index.consent_given().unwrap());
    assert_eq!(index.selected_drives().unwrap(), vec![selected_drive]);
    assert!(index.scan_state(Mode::Media).unwrap().is_some());
    assert!(index.scan_state(Mode::Docs).unwrap().is_some());
    assert_eq!(index.query(QueryFilter::new(Mode::Docs)).unwrap().total, 0);
    assert!(index.scan_state(Mode::Docs).unwrap().is_some());
}

#[test]
fn persists_scan_target_without_overwriting_other_settings_and_rejects_malformed_values() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let custom_target = shiori::scan_target::ScanTarget::Custom(directory.path().join("Photos"));
    let selected_drive = drive_for(directory.path());

    {
        let mut index = Index::open(&database).unwrap();
        assert_eq!(index.scan_target().unwrap(), None);
        index.set_consent_given(true).unwrap();
        index
            .set_selected_drives(std::slice::from_ref(&selected_drive))
            .unwrap();
        index.set_scan_target(&custom_target).unwrap();
    }

    {
        let mut index = Index::open(&database).unwrap();
        assert_eq!(index.scan_target().unwrap(), Some(custom_target));
        index
            .set_scan_target(&shiori::scan_target::ScanTarget::All)
            .unwrap();
    }

    {
        let index = Index::open(&database).unwrap();
        assert_eq!(
            index.scan_target().unwrap(),
            Some(shiori::scan_target::ScanTarget::All)
        );
        assert!(index.consent_given().unwrap());
        assert_eq!(index.selected_drives().unwrap(), vec![selected_drive]);
    }

    let mut invalid_custom_relative = vec![1];
    invalid_custom_relative.extend(encode_path(Path::new("relative")));
    let mut invalid_custom_parent = vec![1];
    invalid_custom_parent.extend(encode_path(&directory.path().join("..").join("outside")));
    for malformed in [
        vec![0, 1],
        vec![2],
        vec![1, 0xff],
        invalid_custom_relative,
        invalid_custom_parent,
    ] {
        let connection = Connection::open(&database).unwrap();
        connection
            .execute(
                "INSERT INTO settings (key, value) VALUES ('scan_target', ?1) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![malformed],
            )
            .unwrap();
        drop(connection);
        assert!(Index::open(&database).unwrap().scan_target().is_err());
    }
}

#[test]
fn scan_handoff_round_trips_scopes_without_overwriting_user_settings_or_index() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let selected_drive = drive_for(directory.path());
    let media_file = directory.path().join("Photo.jpg");
    let custom_target = shiori::scan_target::ScanTarget::Custom(directory.path().join("Saved"));
    let requester_sid = "S-1-5-21-11-22-33-1001";
    let token = "a".repeat(64);
    let request = ScanRequest {
        mode: Mode::Docs,
        scopes: vec![
            ScanScope::Recursive(selected_drive.clone()),
            ScanScope::Recursive(directory.path().join("SecondRoot")),
            ScanScope::Recursive(directory.path().join("Photos-旅行")),
        ],
    };

    let mut index = Index::open(&database).unwrap();
    index
        .set_consent_and_selected_drives(true, std::slice::from_ref(&selected_drive))
        .unwrap();
    index.set_scan_target(&custom_target).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![entry(&media_file, Mode::Media, Category::Image, 1)],
            vec![directory.path().to_path_buf()],
        ))
        .unwrap();

    index
        .save_scan_handoff(&token, requester_sid, &request)
        .unwrap();
    assert_eq!(
        index
            .consume_scan_handoff(&token, requester_sid, requester_sid)
            .unwrap(),
        request
    );
    assert!(index
        .consume_scan_handoff(&token, requester_sid, requester_sid)
        .is_err());
    assert!(index.consent_given().unwrap());
    assert_eq!(index.selected_drives().unwrap(), vec![selected_drive]);
    assert_eq!(index.scan_target().unwrap(), Some(custom_target));
    assert_eq!(index.query(QueryFilter::new(Mode::Media)).unwrap().total, 1);
}

#[test]
fn invalid_handoff_token_or_sid_does_not_consume_the_saved_request() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let requester_sid = "S-1-5-21-11-22-33-1001";
    let token = "b".repeat(64);
    let request = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(drive_for(directory.path()))],
    };
    let mut index = Index::open(&database).unwrap();
    index.set_consent_given(true).unwrap();
    index
        .save_scan_handoff(&token, requester_sid, &request)
        .unwrap();

    assert!(index
        .consume_scan_handoff(&"c".repeat(64), requester_sid, requester_sid)
        .is_err());
    assert!(index
        .consume_scan_handoff(&token, "S-1-5-21-99-88-77-1002", requester_sid)
        .is_err());
    assert_eq!(
        index
            .consume_scan_handoff(&token, requester_sid, requester_sid)
            .unwrap(),
        request
    );
}

#[test]
fn missing_consent_and_malformed_handoffs_are_rejected_without_consumption() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let requester_sid = "S-1-5-21-11-22-33-1001";
    let token = "d".repeat(64);
    let request = ScanRequest {
        mode: Mode::Docs,
        scopes: vec![ScanScope::Recursive(directory.path().to_path_buf())],
    };
    let mut index = Index::open(&database).unwrap();
    index.set_consent_given(true).unwrap();
    index
        .save_scan_handoff(&token, requester_sid, &request)
        .unwrap();
    index.set_consent_given(false).unwrap();
    assert!(index
        .consume_scan_handoff(&token, requester_sid, requester_sid)
        .is_err());
    index.set_consent_given(true).unwrap();

    let key = format!("pending_scan_handoff:{token}");
    let connection = Connection::open(&database).unwrap();
    connection
        .execute(
            "UPDATE settings SET value = ?1 WHERE key = ?2",
            params![vec![1u8, 2, 3], &key],
        )
        .unwrap();
    assert!(index
        .consume_scan_handoff(&token, requester_sid, requester_sid)
        .is_err());
    assert!(connection
        .query_row(
            "SELECT 1 FROM settings WHERE key = ?1",
            params![key],
            |_| Ok(()),
        )
        .is_ok());
}

#[test]
fn handoff_rejects_direct_and_invalid_recursive_scopes() {
    let directory = tempfile::tempdir().unwrap();
    let mut index = Index::open(directory.path().join("index.sqlite")).unwrap();
    index.set_consent_given(true).unwrap();
    let requester_sid = "S-1-5-21-11-22-33-1001";

    for (token, scope) in [
        (
            "e".repeat(64),
            ScanScope::Direct(directory.path().to_path_buf()),
        ),
        (
            "f".repeat(64),
            ScanScope::Recursive(PathBuf::from("relative")),
        ),
    ] {
        let request = ScanRequest {
            mode: Mode::Media,
            scopes: vec![scope],
        };
        assert!(index
            .save_scan_handoff(&token, requester_sid, &request)
            .is_err());
    }

    let request = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(directory.path().to_path_buf())],
    };
    assert!(index
        .save_scan_handoff(&"0".repeat(64), "S-1-5", &request)
        .is_err());
}

#[test]
fn discarding_a_handoff_removes_only_the_exact_token() {
    let directory = tempfile::tempdir().unwrap();
    let mut index = Index::open(directory.path().join("index.sqlite")).unwrap();
    index.set_consent_given(true).unwrap();
    let requester_sid = "S-1-5-21-11-22-33-1001";
    let request = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(drive_for(directory.path()))],
    };
    let first = "1".repeat(64);
    let second = "2".repeat(64);
    index
        .save_scan_handoff(&first, requester_sid, &request)
        .unwrap();
    index
        .save_scan_handoff(&second, requester_sid, &request)
        .unwrap();

    assert!(index.discard_scan_handoff(&first).unwrap());
    assert!(!index.discard_scan_handoff(&first).unwrap());
    assert_eq!(
        index
            .consume_scan_handoff(&second, requester_sid, requester_sid)
            .unwrap(),
        request
    );
}

#[test]
fn unverified_scan_preserves_scan_state_but_verified_empty_scan_records_it() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let mut index = Index::open(&database).unwrap();
    let mut unverified = scanned(Mode::Docs, Vec::new(), Vec::new());
    unverified
        .unverified_paths
        .push(directory.path().to_path_buf());
    index.reconcile(unverified.clone()).unwrap();
    assert_eq!(index.scan_state(Mode::Docs).unwrap(), None);

    index
        .reconcile(scanned(
            Mode::Docs,
            Vec::new(),
            vec![directory.path().to_path_buf()],
        ))
        .unwrap();
    assert!(index.scan_state(Mode::Docs).unwrap().is_some());

    let connection = Connection::open(&database).unwrap();
    connection
        .execute(
            "UPDATE mode_scan_state SET completed_at_utc_seconds = 0 WHERE mode = 'docs'",
            [],
        )
        .unwrap();
    drop(connection);
    let prior = index.scan_state(Mode::Docs).unwrap();
    index.reconcile(unverified).unwrap();
    assert_eq!(index.scan_state(Mode::Docs).unwrap(), prior);
    drop(index);
    let index = Index::open(&database).unwrap();
    assert_eq!(index.scan_state(Mode::Docs).unwrap(), prior);
}

#[test]
fn parent_components_are_ambiguous_and_never_remove_indexed_entries() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("parent");
    let escaped = root.join("..").join("outside").join("keep.jpg");
    assert_eq!(compare_paths(&escaped, &root), PathRelation::Ambiguous);
    assert_eq!(compare_paths(&root, &escaped), PathRelation::Ambiguous);
    assert_eq!(compare_paths(&escaped, &escaped), PathRelation::Ambiguous);

    let mut index = Index::open(directory.path().join("index.sqlite")).unwrap();
    let item = entry(&escaped, Mode::Media, Category::Image, 1);
    index
        .reconcile(scanned(Mode::Media, vec![item.clone()], vec![root.clone()]))
        .unwrap();
    let report = index
        .remove_missing_subtree(&root, directory.path(), drive_root(directory.path()))
        .unwrap();
    assert_eq!(report.removed, 0);
    assert_eq!(report.preserved_ambiguous, 1);

    let report = index
        .reconcile(scanned(
            Mode::Media,
            Vec::new(),
            vec![item.parent_folder.clone()],
        ))
        .unwrap();
    assert_eq!(report.removed, 0);
    assert_eq!(report.preserved_ambiguous, 1);
    let items = index.query(QueryFilter::new(Mode::Media)).unwrap().entries;
    assert_eq!(items, vec![item]);
}

#[cfg(windows)]
#[test]
fn removal_preserves_entries_when_verified_drive_differs() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let folder = root.join("Gone");
    let item = entry(&folder.join("keep.jpg"), Mode::Media, Category::Image, 1);
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![item.clone()],
            vec![folder.clone()],
        ))
        .unwrap();

    let other_drive = if drive_root(root).as_path() == Path::new(r"D:\") {
        PathBuf::from(r"E:\")
    } else {
        PathBuf::from(r"D:\")
    };
    assert!(index
        .remove_missing_subtree(&folder, root, &other_drive)
        .is_err());
    assert_eq!(
        index.query(QueryFilter::new(Mode::Media)).unwrap().entries,
        vec![item]
    );
}

#[test]
fn query_searches_filters_and_pages_stably_with_mode_isolation() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let folder_a = root.join("Archive");
    let folder_b = root.join("archive");
    let page_folder = root.join("Pages");
    let files = [
        entry(
            &folder_a.join("Summer Photo.JPG"),
            Mode::Media,
            Category::Image,
            1_705_276_800,
        ),
        entry(
            &folder_a.join("clip.MP4"),
            Mode::Media,
            Category::Video,
            1_705_276_800,
        ),
        entry(
            &folder_b.join("winter.png"),
            Mode::Media,
            Category::Image,
            1_707_955_200,
        ),
        entry(
            &folder_a.join("Report.PDF"),
            Mode::Docs,
            Category::Document,
            1_705_276_800,
        ),
    ];
    let page_entries = [
        entry(
            &page_folder.join("Zulu.jpg"),
            Mode::Media,
            Category::Image,
            1_710_460_800,
        ),
        entry(
            &page_folder.join("alpha.png"),
            Mode::Media,
            Category::Image,
            1_710_460_800,
        ),
        entry(
            &page_folder.join("Mike.gif"),
            Mode::Media,
            Category::Image,
            1_710_460_800,
        ),
        entry(
            &page_folder.join("beta.webp"),
            Mode::Media,
            Category::Image,
            1_710_460_800,
        ),
        entry(
            &page_folder.join("Echo.bmp"),
            Mode::Media,
            Category::Image,
            1_710_460_800,
        ),
    ];
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    let mut media_batch = files[..3].to_vec();
    media_batch.extend(page_entries.iter().cloned());
    index
        .reconcile(scanned(
            Mode::Media,
            media_batch,
            vec![folder_a.clone(), folder_b.clone(), page_folder.clone()],
        ))
        .unwrap();
    index
        .reconcile(scanned(
            Mode::Docs,
            vec![files[3].clone()],
            vec![folder_a.clone()],
        ))
        .unwrap();

    let mut search = QueryFilter::new(Mode::Media);
    search.search = Some("SUMMER".to_owned());
    assert_eq!(index.query(search).unwrap().total, 1);

    let mut search = QueryFilter::new(Mode::Media);
    search.search = Some(".Mp4".to_owned());
    assert_eq!(index.query(search).unwrap().total, 1);

    let mut search = QueryFilter::new(Mode::Media);
    search.search = Some("ARCHIVE\\clip".to_owned());
    #[cfg(not(windows))]
    {
        search.search = Some("archive/clip".to_owned());
    }
    assert_eq!(index.query(search).unwrap().total, 1);

    let mut category = QueryFilter::new(Mode::Media);
    category.category = Some(Category::Video);
    assert_eq!(index.query(category).unwrap().total, 1);

    let mut drive = QueryFilter::new(Mode::Media);
    drive.drive = Some(drive_for(&files[0].full_path));
    assert_eq!(index.query(drive).unwrap().total, 8);

    let mut parent = QueryFilter::new(Mode::Media);
    parent.parent_folder = Some(folder_a.clone());
    assert_eq!(index.query(parent).unwrap().total, 3);

    let mut parent_other_case = QueryFilter::new(Mode::Media);
    parent_other_case.parent_folder = Some(root.join("ARCHIVE"));
    assert_eq!(index.query(parent_other_case).unwrap().total, 3);

    let mut month = QueryFilter::new(Mode::Media);
    month.modified_month = Some((2024, 1));
    assert_eq!(index.query(month).unwrap().total, 2);

    let mut docs_only = QueryFilter::new(Mode::Docs);
    docs_only.category = Some(Category::Document);
    assert_eq!(index.query(docs_only).unwrap().total, 1);

    let mut expected: Vec<PathBuf> = files[..3]
        .iter()
        .chain(page_entries.iter())
        .map(|item| item.full_path.clone())
        .collect();
    expected.sort_by_key(|path| path_key(path));

    let mut paged = Vec::new();
    let mut page_filter = QueryFilter::new(Mode::Media);
    page_filter.limit = 2;
    loop {
        let page = index.query(page_filter.clone()).unwrap();
        assert_eq!(page.total, expected.len() as u64);
        if page.entries.is_empty() {
            break;
        }
        assert!(page.entries.len() <= 2);
        page_filter.offset += page.entries.len() as u64;
        paged.extend(page.entries.into_iter().map(|item| item.full_path));
    }
    assert_eq!(paged, expected);
}

#[test]
fn parent_filter_is_recursive_component_safe_and_composes_with_filters_and_pages() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let photos = root.join("Photos");
    let nested = photos.join("Nested");
    let sibling = root.join("Photos-old");
    let direct = entry(
        &photos.join("direct.jpg"),
        Mode::Media,
        Category::Image,
        1_705_276_800,
    );
    let deep = entry(
        &nested.join("deep.jpg"),
        Mode::Media,
        Category::Image,
        1_705_276_800,
    );
    let deep_video = entry(
        &nested.join("deep.mp4"),
        Mode::Media,
        Category::Video,
        1_705_276_800,
    );
    let later = entry(
        &nested.join("later.jpg"),
        Mode::Media,
        Category::Image,
        1_710_460_800,
    );
    let outside = entry(
        &sibling.join("outside.jpg"),
        Mode::Media,
        Category::Image,
        1_705_276_800,
    );
    let mut paged_files: Vec<Entry> = (0..5)
        .map(|number| {
            entry(
                &nested.join(format!("trip-{number}.jpg")),
                Mode::Media,
                Category::Image,
                1_705_276_800,
            )
        })
        .collect();
    let mut all = vec![
        direct.clone(),
        deep.clone(),
        deep_video.clone(),
        later.clone(),
        outside.clone(),
    ];
    all.extend(paged_files.iter().cloned());
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            all,
            vec![photos.clone(), nested.clone(), sibling.clone()],
        ))
        .unwrap();

    let mut scoped = QueryFilter::new(Mode::Media);
    scoped.parent_folder = Some(photos.clone());
    scoped.limit = 100;
    let page = index.query(scoped).unwrap();
    assert_eq!(page.total, 9);
    let scoped_paths: Vec<PathBuf> = page
        .entries
        .into_iter()
        .map(|item| item.full_path)
        .collect();
    assert!(scoped_paths.contains(&direct.full_path));
    assert!(scoped_paths.contains(&deep.full_path));
    assert!(!scoped_paths.contains(&outside.full_path));

    let mut sibling_scope = QueryFilter::new(Mode::Media);
    sibling_scope.parent_folder = Some(sibling.clone());
    assert_eq!(index.query(sibling_scope).unwrap().total, 1);

    let mut combined = QueryFilter::new(Mode::Media);
    combined.parent_folder = Some(photos.clone());
    combined.search = Some("TRIP".to_owned());
    combined.category = Some(Category::Image);
    combined.drive = Some(drive_for(&direct.full_path));
    combined.modified_month = Some((2024, 1));
    combined.limit = 2;
    paged_files.sort_by_key(|item| path_key(&item.full_path));
    let expected: Vec<PathBuf> = paged_files.into_iter().map(|item| item.full_path).collect();
    let mut paged = Vec::new();
    loop {
        let page = index.query(combined.clone()).unwrap();
        assert_eq!(page.total, expected.len() as u64);
        if page.entries.is_empty() {
            break;
        }
        assert!(page.entries.len() <= 2);
        combined.offset += page.entries.len() as u64;
        paged.extend(page.entries.into_iter().map(|item| item.full_path));
    }
    assert_eq!(paged, expected);
}

#[test]
fn folder_summaries_report_direct_counts_and_zero_count_ancestors() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let photos = root.join("Photos");
    let nested = photos.join("Nested");
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                entry(&photos.join("direct.jpg"), Mode::Media, Category::Image, 1),
                entry(&nested.join("deep.jpg"), Mode::Media, Category::Image, 1),
                entry(&nested.join("deep2.jpg"), Mode::Media, Category::Image, 1),
            ],
            vec![photos.clone(), nested.clone()],
        ))
        .unwrap();

    let summaries = index
        .folder_summaries(&QueryFilter::new(Mode::Media))
        .unwrap();
    let count = |folder: &Path| {
        summaries
            .iter()
            .find(|summary| summary.path_key == path_key(folder))
            .map(|summary| summary.matching_files)
    };
    assert_eq!(count(&photos), Some(1));
    assert_eq!(count(&nested), Some(2));
    assert_eq!(count(root), Some(0));
}

#[test]
fn folder_summaries_respect_active_filters() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let photos = root.join("Photos");
    let nested = photos.join("Nested");
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                entry(&nested.join("deep.jpg"), Mode::Media, Category::Image, 1),
                entry(&nested.join("deep2.jpg"), Mode::Media, Category::Image, 1),
            ],
            vec![photos.clone(), nested.clone()],
        ))
        .unwrap();

    let mut filter = QueryFilter::new(Mode::Media);
    filter.search = Some("deep2".to_owned());
    let summaries = index.folder_summaries(&filter).unwrap();
    let count = |folder: &Path| {
        summaries
            .iter()
            .find(|summary| summary.path_key == path_key(folder))
            .map(|summary| summary.matching_files)
    };
    assert_eq!(count(&nested), Some(1));
    assert_eq!(count(&photos), Some(0));
}

#[test]
fn folder_children_page_only_direct_files_of_the_requested_folder() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let photos = root.join("Photos");
    let nested = photos.join("Nested");
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                entry(&photos.join("direct.jpg"), Mode::Media, Category::Image, 1),
                entry(&nested.join("deep.jpg"), Mode::Media, Category::Image, 1),
                entry(&nested.join("deep2.jpg"), Mode::Media, Category::Image, 1),
            ],
            vec![photos.clone(), nested.clone()],
        ))
        .unwrap();

    let photos_page = index
        .folder_children(&QueryFilter::new(Mode::Media), &photos)
        .unwrap();
    assert_eq!(photos_page.total, 1);
    assert_eq!(photos_page.entries.len(), 1);

    let mut filter = QueryFilter::new(Mode::Media);
    filter.limit = 1;
    let first = index.folder_children(&filter, &nested).unwrap();
    filter.offset = 1;
    let second = index.folder_children(&filter, &nested).unwrap();
    assert_eq!(first.total, 2);
    assert_eq!(first.entries.len(), 1);
    assert_eq!(second.entries.len(), 1);
    assert_ne!(first.entries[0].full_path, second.entries[0].full_path);
    assert!(second
        .entries
        .iter()
        .all(|item| item.parent_folder == nested));
}

#[test]
fn ascii_case_variant_entries_deduplicate_to_one_row_with_last_display_path() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let upper = root.join("Archive").join("Photo.JPG");
    let lower = root.join("archive").join("photo.jpg");
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                entry(&upper, Mode::Media, Category::Image, 1),
                entry(&lower, Mode::Media, Category::Image, 1),
            ],
            vec![root.join("archive")],
        ))
        .unwrap();

    let page = index.query(QueryFilter::new(Mode::Media)).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.entries[0].full_path, lower);
    assert_eq!(page.entries[0].parent_folder, root.join("archive"));

    let mut parent = QueryFilter::new(Mode::Media);
    parent.parent_folder = Some(root.join("ARCHIVE"));
    assert_eq!(index.query(parent).unwrap().total, 1);

    let report = index
        .reconcile(scanned(Mode::Media, Vec::new(), vec![root.join("ARCHIVE")]))
        .unwrap();
    assert_eq!(report.removed, 1);
    assert_eq!(index.query(QueryFilter::new(Mode::Media)).unwrap().total, 0);
}

#[test]
fn reconciliation_replaces_only_exact_verified_directories_and_preserves_unverified_paths() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let verified = root.join("Photos");
    let unverified = verified.join("Unverified");
    let sibling = root.join("Photos-old");
    let old_verified = entry(&verified.join("stale.jpg"), Mode::Media, Category::Image, 1);
    let old_current = entry(&verified.join("fresh.jpg"), Mode::Media, Category::Image, 1);
    let unverified_child = unverified.join("Blocked");
    let old_unverified = entry(
        &unverified_child.join("keep.jpg"),
        Mode::Media,
        Category::Image,
        1,
    );
    let old_sibling = entry(
        &sibling.join("sibling.jpg"),
        Mode::Media,
        Category::Image,
        1,
    );
    let old_docs = entry(
        &verified.join("report.pdf"),
        Mode::Docs,
        Category::Document,
        1,
    );
    let new_verified = entry(&verified.join("fresh.jpg"), Mode::Media, Category::Image, 2);

    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                old_verified.clone(),
                old_current,
                old_unverified.clone(),
                old_sibling.clone(),
            ],
            vec![verified.clone(), unverified_child.clone(), sibling.clone()],
        ))
        .unwrap();
    index
        .reconcile(scanned(
            Mode::Docs,
            vec![old_docs.clone()],
            vec![verified.clone()],
        ))
        .unwrap();

    let mut result = scanned(
        Mode::Media,
        vec![new_verified.clone()],
        vec![verified.clone()],
    );
    result.unverified_paths.push(unverified_child);
    let report = index.reconcile(result).unwrap();
    assert_eq!(report.preserved_unverified, 1);
    assert_eq!(report.removed, 2);

    let indexed_entries = index.query(QueryFilter::new(Mode::Media)).unwrap().entries;
    let indexed: Vec<_> = indexed_entries
        .iter()
        .map(|item| item.full_path.clone())
        .collect();
    assert!(indexed.contains(&new_verified.full_path));
    assert!(indexed_entries.contains(&new_verified));
    assert!(!indexed.contains(&old_verified.full_path));
    assert!(indexed.contains(&old_unverified.full_path));
    assert!(indexed.contains(&old_sibling.full_path));
    assert_eq!(
        index.query(QueryFilter::new(Mode::Docs)).unwrap().entries,
        vec![old_docs]
    );
}

#[test]
fn compare_paths_treats_ascii_case_variants_as_equal_and_non_ascii_as_ambiguous() {
    let root = Path::new("C:/Users/Shiori/Photos");
    assert_eq!(
        compare_paths(Path::new("c:/users/shiori/PHOTOS"), root),
        PathRelation::Equal
    );
    assert_eq!(
        compare_paths(
            Path::new("C:/Users/Shiori/Photos/a.jpg"),
            Path::new("c:/USERS/shiori")
        ),
        PathRelation::Descendant
    );
    assert_eq!(
        compare_paths(Path::new("C:/Users/Shiori/Photos2"), root),
        PathRelation::Disjoint
    );
    assert_eq!(
        compare_paths(Path::new("C:/Ünïcode"), Path::new("C:/ünïcode")),
        PathRelation::Ambiguous
    );
}

#[test]
fn reconciliation_treats_ascii_case_variants_as_the_same_folder() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let indexed_folder = root.join("CaseFolder");
    let differently_cased = root.join("casefolder");
    let sibling = root.join("CaseFolder2");
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                entry(
                    &indexed_folder.join("keep.jpg"),
                    Mode::Media,
                    Category::Image,
                    1,
                ),
                entry(
                    &sibling.join("sibling.jpg"),
                    Mode::Media,
                    Category::Image,
                    1,
                ),
            ],
            vec![indexed_folder.clone(), sibling.clone()],
        ))
        .unwrap();

    let report = index
        .reconcile(scanned(Mode::Media, Vec::new(), vec![differently_cased]))
        .unwrap();
    assert_eq!(report.removed, 1);
    assert_eq!(report.preserved_ambiguous, 0);
    let remaining: Vec<_> = index
        .query(QueryFilter::new(Mode::Media))
        .unwrap()
        .entries
        .into_iter()
        .map(|item| item.full_path)
        .collect();
    assert_eq!(remaining, vec![sibling.join("sibling.jpg")]);
}

#[test]
fn reconciliation_preserves_non_ascii_case_variants() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let indexed_folder = root.join("Éclair");
    let differently_cased = root.join("éclair");
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![entry(
                &indexed_folder.join("keep.jpg"),
                Mode::Media,
                Category::Image,
                1,
            )],
            vec![indexed_folder.clone()],
        ))
        .unwrap();

    let report = index
        .reconcile(scanned(Mode::Media, Vec::new(), vec![differently_cased]))
        .unwrap();
    assert_eq!(report.preserved_ambiguous, 1);
    assert_eq!(report.removed, 0);
    assert_eq!(
        index.query(QueryFilter::new(Mode::Media)).unwrap().total,
        1,
        "non-ASCII case ambiguity must never be treated as proof that the old path is absent"
    );
}

#[test]
fn removal_respects_case_variant_siblings() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let indexed_folder = root.join("CaseFolder");
    let differently_cased = root.join("casefolder");
    let sibling = root.join("CaseFolder2");
    let docs_entry = entry(
        &indexed_folder.join("keep.pdf"),
        Mode::Docs,
        Category::Document,
        1,
    );
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                entry(
                    &indexed_folder.join("keep.jpg"),
                    Mode::Media,
                    Category::Image,
                    1,
                ),
                entry(
                    &sibling.join("sibling.jpg"),
                    Mode::Media,
                    Category::Image,
                    1,
                ),
            ],
            vec![indexed_folder.clone(), sibling.clone()],
        ))
        .unwrap();
    index
        .reconcile(scanned(
            Mode::Docs,
            vec![docs_entry],
            vec![indexed_folder.clone()],
        ))
        .unwrap();

    let report = index
        .remove_missing_subtree(&differently_cased, root, drive_root(root))
        .unwrap();
    assert_eq!(report.removed, 2);
    let remaining: Vec<_> = index
        .query(QueryFilter::new(Mode::Media))
        .unwrap()
        .entries
        .into_iter()
        .map(|item| item.full_path)
        .collect();
    assert_eq!(remaining, vec![sibling.join("sibling.jpg")]);
    assert_eq!(index.query(QueryFilter::new(Mode::Docs)).unwrap().total, 0);
}

#[test]
fn failed_reconciliation_rolls_back_deletions_insertions_and_scan_state() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let folder = directory.path().join("Folder");
    let old = entry(&folder.join("old.jpg"), Mode::Media, Category::Image, 1);
    let new = entry(&folder.join("new.jpg"), Mode::Media, Category::Image, 2);
    let mut index = Index::open(&database).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![old.clone()],
            vec![folder.clone()],
        ))
        .unwrap();
    let old_state = index.scan_state(Mode::Media).unwrap().unwrap();

    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER reject_test_delete BEFORE DELETE ON entries
             BEGIN SELECT RAISE(ABORT, 'injected database failure'); END;",
        )
        .unwrap();
    drop(connection);

    let error = index.reconcile(scanned(Mode::Media, vec![new.clone()], vec![folder]));
    assert!(error.is_err());
    let queried = index.query(QueryFilter::new(Mode::Media)).unwrap();
    assert_eq!(queried.total, 1);
    assert_eq!(queried.entries[0].full_path, old.full_path);
    assert_eq!(
        index.scan_state(Mode::Media).unwrap().unwrap(),
        old_state,
        "failed reconciliation must retain the previous scan timestamp"
    );
}

#[cfg(windows)]
#[test]
fn database_round_trip_preserves_non_unicode_windows_paths_and_names() {
    use std::os::windows::ffi::OsStringExt;

    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let folder = PathBuf::from(r"C:\nonunicode");
    let name = OsString::from_wide(&[
        b'f' as u16,
        0xD800,
        b'.' as u16,
        b'j' as u16,
        b'p' as u16,
        b'g' as u16,
    ]);
    let path = folder.join(&name);
    let item = Entry {
        full_path: path.clone(),
        file_name: name.clone(),
        extension: "jpg".to_owned(),
        parent_folder: folder.clone(),
        drive: PathBuf::from(r"C:\"),
        size_bytes: 1,
        modified_timestamp: 1,
        category: Category::Image,
        mode: Mode::Media,
    };

    let mut index = Index::open(&database).unwrap();
    index
        .reconcile(scanned(Mode::Media, vec![item], vec![folder]))
        .unwrap();
    let returned = index
        .query(QueryFilter::new(Mode::Media))
        .unwrap()
        .entries
        .pop()
        .unwrap();
    assert_eq!(returned.full_path, path);
    assert_eq!(returned.file_name, name);
}

#[test]
fn path_key_folds_ascii_case_and_keeps_component_boundaries_and_non_ascii_distinct() {
    assert_eq!(
        path_key(Path::new("root/Archive/Photo.JPG")),
        path_key(Path::new("root/archive/photo.jpg"))
    );
    assert_ne!(
        path_key(Path::new("root/ab")),
        path_key(Path::new("root/a/b"))
    );
    assert_ne!(path_key(Path::new("root/Ä")), path_key(Path::new("root/ä")));
    assert_eq!(
        compare_paths(Path::new("root/Ä"), Path::new("root/ä")),
        PathRelation::Ambiguous
    );
}

#[cfg(windows)]
#[test]
fn path_key_normalizes_windows_separators_and_trailing_separators() {
    let backslash = Path::new(r"C:\Folder\Photo.JPG");
    let slash = Path::new("C:/folder//photo.jpg");
    assert_eq!(path_key(backslash), path_key(slash));
    assert_eq!(ascii_fold_key(backslash), ascii_fold_key(slash));
    assert_eq!(compare_paths(backslash, slash), PathRelation::Equal);
    assert_eq!(
        path_key(Path::new(r"C:\Folder\")),
        path_key(Path::new("C:/folder"))
    );
    assert_ne!(
        path_key(Path::new(r"C:\ab")),
        path_key(Path::new(r"C:\a\b"))
    );
}

const V1_SCHEMA: &str = "
    CREATE TABLE entries (
        mode TEXT NOT NULL CHECK (mode IN ('media', 'docs')),
        path_key BLOB NOT NULL,
        full_path BLOB NOT NULL,
        path_search TEXT NOT NULL,
        file_name BLOB NOT NULL,
        file_name_search TEXT NOT NULL,
        extension TEXT NOT NULL,
        extension_search TEXT NOT NULL,
        parent_path BLOB NOT NULL,
        parent_search TEXT NOT NULL,
        drive_path BLOB NOT NULL,
        size_bytes INTEGER NOT NULL,
        modified_timestamp INTEGER NOT NULL,
        category TEXT NOT NULL CHECK (category IN ('image', 'video', 'document')),
        PRIMARY KEY (mode, path_key)
    ) WITHOUT ROWID;
    CREATE INDEX entries_mode_name ON entries(mode, file_name_search);
    CREATE INDEX entries_mode_extension ON entries(mode, extension_search);
    CREATE INDEX entries_mode_category ON entries(mode, category);
    CREATE INDEX entries_mode_parent ON entries(mode, parent_path);
    CREATE INDEX entries_mode_drive ON entries(mode, drive_path);
    CREATE INDEX entries_mode_modified ON entries(mode, modified_timestamp);
    CREATE INDEX entries_path_order ON entries(path_key);
    CREATE TABLE settings (key TEXT PRIMARY KEY NOT NULL, value BLOB NOT NULL) WITHOUT ROWID;
    CREATE TABLE mode_scan_state (
        mode TEXT PRIMARY KEY NOT NULL CHECK (mode IN ('media', 'docs')),
        completed_at_utc_seconds INTEGER NOT NULL
    ) WITHOUT ROWID;
    PRAGMA user_version = 1;
";

/// Writes a row the way schema version 1 did: raw `encode_path` bytes as the identity.
fn insert_v1_row(connection: &Connection, full_path: &Path, size: i64, timestamp: i64) {
    let file_name = full_path.file_name().unwrap();
    let parent = full_path.parent().unwrap();
    connection
        .execute(
            "INSERT INTO entries (
                 mode, path_key, full_path, path_search, file_name, file_name_search,
                 extension, extension_search, parent_path, parent_search, drive_path,
                 size_bytes, modified_timestamp, category
             ) VALUES ('media', ?1, ?2, ?3, ?4, ?5, 'jpg', 'jpg', ?6, ?7, ?8, ?9, ?10, 'image')",
            params![
                encode_path(full_path),
                encode_path(full_path),
                full_path.to_string_lossy().to_lowercase(),
                encode_os_str(file_name),
                file_name.to_string_lossy().to_lowercase(),
                encode_path(parent),
                parent.to_string_lossy().to_lowercase(),
                encode_path(&drive_for(full_path)),
                size,
                timestamp,
            ],
        )
        .unwrap();
}

#[test]
fn version_one_database_is_rekeyed_on_open_and_keeps_settings_and_scan_state() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let root = directory.path().join("root");
    let winner = root.join("archive").join("photo.jpg");
    {
        let connection = Connection::open(&database).unwrap();
        connection.execute_batch(V1_SCHEMA).unwrap();
        connection
            .execute(
                "INSERT INTO settings (key, value) VALUES ('consent_given', ?1)",
                params![vec![1u8]],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO mode_scan_state (mode, completed_at_utc_seconds) VALUES ('media', 12345)",
                [],
            )
            .unwrap();
        insert_v1_row(&connection, &root.join("Archive").join("Photo.JPG"), 1, 100);
        insert_v1_row(&connection, &winner, 2, 200);
        insert_v1_row(&connection, &root.join("Other").join("Other.jpg"), 3, 300);
        #[cfg(windows)]
        insert_v1_row(
            &connection,
            Path::new(&format!("{}/Archive/photo.jpg", root.display())),
            4,
            400,
        );
    }

    let index = Index::open(&database).unwrap();
    let page = index.query(QueryFilter::new(Mode::Media)).unwrap();
    assert_eq!(page.total, 2);
    let rekeyed = page
        .entries
        .iter()
        .find(|item| item.full_path == winner)
        .unwrap();
    assert_eq!(rekeyed.size_bytes, 2);
    assert_eq!(rekeyed.modified_timestamp, 200);
    assert!(index.consent_given().unwrap());
    assert_eq!(
        index
            .scan_state(Mode::Media)
            .unwrap()
            .unwrap()
            .completed_at_utc_seconds,
        12345
    );

    let mut parent = QueryFilter::new(Mode::Media);
    parent.parent_folder = Some(root.join("ARCHIVE"));
    assert_eq!(index.query(parent).unwrap().total, 1);

    let mut by_folder = QueryFilter::new(Mode::Media);
    by_folder.parent_folder = Some(root.join("archive"));
    assert_eq!(index.query(by_folder).unwrap().total, 1);
    drop(index);

    let raw = Connection::open(&database).unwrap();
    let version: i64 = raw
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 2);
    let stored_key: Vec<u8> = raw
        .query_row(
            "SELECT path_key FROM entries WHERE full_path = ?1",
            params![encode_path(&winner)],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored_key, path_key(&winner));
}

#[test]
fn failed_version_one_migration_rolls_back_and_leaves_database_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let good = directory.path().join("root").join("good.jpg");
    {
        let connection = Connection::open(&database).unwrap();
        connection.execute_batch(V1_SCHEMA).unwrap();
        insert_v1_row(&connection, &good, 1, 1);
        connection
            .execute(
                "INSERT INTO entries (
                     mode, path_key, full_path, path_search, file_name, file_name_search,
                     extension, extension_search, parent_path, parent_search, drive_path,
                     size_bytes, modified_timestamp, category
                 ) VALUES ('media', X'FF02', X'FF', '', X'FF', '', 'jpg', 'jpg', X'FF', '', X'FF', 1, 1, 'image')",
                [],
            )
            .unwrap();
    }

    let result = Index::open(&database);
    assert!(matches!(result, Err(IndexError::Sqlite(_))));

    let raw = Connection::open(&database).unwrap();
    let version: i64 = raw
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 1);
    let count: i64 = raw
        .query_row("SELECT COUNT(*) FROM entries", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2);
    let stale_key: i64 = raw
        .query_row(
            "SELECT COUNT(*) FROM entries WHERE path_key = ?1",
            params![encode_path(&good)],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stale_key, 1);
}

#[test]
fn future_schema_version_is_rejected_without_migration() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    Connection::open(&database)
        .unwrap()
        .pragma_update(None, "user_version", 3)
        .unwrap();

    let result = Index::open(&database);
    assert!(matches!(result, Err(IndexError::UnsupportedSchema(3))));
}
