use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::ffi::OsString;

use rusqlite::Connection;
use shiori::index::{Index, QueryFilter};
use shiori::paths::{compare_paths, PathRelation};
use shiori::scanner::{Category, Entry, Mode, ScanResult};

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
        assert_eq!(
            index.query(QueryFilter::new(Mode::Docs)).unwrap().total,
            0
        );
        index.set_consent_given(true).unwrap();
        index
            .set_selected_drives(&[selected_drive.clone()])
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
    assert_eq!(
        index.query(QueryFilter::new(Mode::Docs)).unwrap().total,
        0
    );
    assert!(index.scan_state(Mode::Docs).unwrap().is_some());
}

#[test]
fn unverified_scan_preserves_scan_state_but_verified_empty_scan_records_it() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let mut index = Index::open(&database).unwrap();
    let mut unverified = scanned(Mode::Docs, Vec::new(), Vec::new());
    unverified.unverified_paths.push(directory.path().to_path_buf());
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
    let report = index.remove_missing_subtree(&root).unwrap();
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

#[test]
fn query_searches_filters_and_pages_stably_with_mode_isolation() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let folder_a = root.join("Archive");
    let folder_b = root.join("archive");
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
    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            files[..3].to_vec(),
            vec![folder_a.clone(), folder_b.clone()],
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
    search.search = Some("Mp4".to_owned());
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
    assert_eq!(index.query(drive).unwrap().total, 3);

    let mut parent = QueryFilter::new(Mode::Media);
    parent.parent_folder = Some(folder_a.clone());
    assert_eq!(index.query(parent).unwrap().total, 2);

    let mut month = QueryFilter::new(Mode::Media);
    month.modified_month = Some((2024, 1));
    assert_eq!(index.query(month).unwrap().total, 2);

    let mut docs_only = QueryFilter::new(Mode::Docs);
    docs_only.category = Some(Category::Document);
    assert_eq!(index.query(docs_only).unwrap().total, 1);

    let mut first_page = QueryFilter::new(Mode::Media);
    first_page.limit = 2;
    let first = index.query(first_page.clone()).unwrap();
    assert_eq!(first.total, 3);
    assert_eq!(first.entries.len(), 2);
    first_page.offset = 2;
    let second = index.query(first_page).unwrap();
    assert_eq!(second.entries.len(), 1);
    assert!(first.entries[0].full_path < first.entries[1].full_path);
    assert_ne!(first.entries[1].full_path, second.entries[0].full_path);
}

#[test]
fn reconciliation_replaces_only_exact_verified_directories_and_preserves_unverified_paths() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let verified = root.join("Verified");
    let unverified = root.join("Unverified");
    let sibling = root.join("Verified-old");
    let old_verified = entry(
        &verified.join("stale.jpg"),
        Mode::Media,
        Category::Image,
        1,
    );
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
    let new_verified = entry(
        &verified.join("fresh.jpg"),
        Mode::Media,
        Category::Image,
        2,
    );

    let mut index = Index::open(root.join("index.sqlite")).unwrap();
    index
        .reconcile(scanned(
            Mode::Media,
            vec![
                old_verified.clone(),
                old_unverified.clone(),
                old_sibling.clone(),
            ],
            vec![verified.clone(), unverified_child.clone(), sibling.clone()],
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
    assert_eq!(report.removed, 1);

    let indexed: Vec<_> = index
        .query(QueryFilter::new(Mode::Media))
        .unwrap()
        .entries
        .into_iter()
        .map(|item| item.full_path)
        .collect();
    assert!(indexed.contains(&new_verified.full_path));
    assert!(!indexed.contains(&old_verified.full_path));
    assert!(indexed.contains(&old_unverified.full_path));
    assert!(indexed.contains(&old_sibling.full_path));
}

#[test]
fn reconciliation_preserves_case_ambiguous_paths_and_removal_respects_siblings() {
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
        .reconcile(scanned(
            Mode::Media,
            Vec::new(),
            vec![differently_cased.clone()],
        ))
        .unwrap();
    assert_eq!(report.preserved_ambiguous, 1);
    assert_eq!(
        index.query(QueryFilter::new(Mode::Media)).unwrap().total,
        2,
        "case ambiguity must never be treated as proof that the old path is absent"
    );

    let report = index.remove_missing_subtree(&indexed_folder).unwrap();
    assert_eq!(report.removed, 2);
    let remaining: Vec<_> = index
        .query(QueryFilter::new(Mode::Media))
        .unwrap()
        .entries
        .into_iter()
        .map(|item| item.full_path)
        .collect();
    assert_eq!(remaining, vec![sibling.join("sibling.jpg")]);
    assert_eq!(
        index.query(QueryFilter::new(Mode::Docs)).unwrap().total,
        0
    );
}

#[test]
fn failed_reconciliation_rolls_back_deletions_insertions_and_scan_state() {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("index.sqlite");
    let folder = directory.path().join("Folder");
    let old = entry(
        &folder.join("old.jpg"),
        Mode::Media,
        Category::Image,
        1,
    );
    let new = entry(
        &folder.join("new.jpg"),
        Mode::Media,
        Category::Image,
        2,
    );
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

    let error = index.reconcile(scanned(
        Mode::Media,
        vec![new.clone()],
        vec![folder],
    ));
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
        .reconcile(scanned(
            Mode::Media,
            vec![item],
            vec![folder],
        ))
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
