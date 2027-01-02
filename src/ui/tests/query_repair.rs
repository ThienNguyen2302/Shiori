#[test]
fn search_filters_and_pagination_build_a_bounded_database_query() {
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image)],
        total: PAGE_SIZE as u64 * 2 + 1,
    }));
    state.reduce(ApplicationAction::SelectResult(PathBuf::from(
        r"C:\Photos\photo.jpg",
    )));
    state.reduce(ApplicationAction::NextPage);
    assert_eq!(state.page_index, 1);
    state.reduce(ApplicationAction::PreviousPage);
    assert_eq!(state.page_index, 0);
    state.reduce(ApplicationAction::NextPage);

    state.reduce(ApplicationAction::SetSearch("annual".to_owned()));
    state.reduce(ApplicationAction::SetCategory(Some(Category::Image)));
    state.reduce(ApplicationAction::SetDriveFilter(Some(drives()[0].clone())));
    state.reduce(ApplicationAction::SetParentFilter(Some(PathBuf::from(
        r"C:\Photos",
    ))));
    state.reduce(ApplicationAction::SetMonthFilter {
        year: "2026".to_owned(),
        month: "11".to_owned(),
    });

    let filter = state.query_filter();
    assert_eq!(filter.mode, Mode::Media);
    assert_eq!(filter.search.as_deref(), Some("annual"));
    assert_eq!(filter.category, Some(Category::Image));
    assert_eq!(filter.drive, Some(drives()[0].clone()));
    assert_eq!(filter.parent_folder, Some(PathBuf::from(r"C:\Photos")));
    assert_eq!(filter.modified_month, Some((2026, 11)));
    assert_eq!(filter.limit, PAGE_SIZE);
    assert_eq!(filter.offset, 0);
    assert!(state.selection.is_none());
    assert_eq!(state.page_index, 0);
}

#[test]
fn repeated_progress_preserves_the_previous_live_result_page() {
    let result = entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image);
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![result.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);
    let original_page = state.results.clone();
    state.reduce(ApplicationAction::SetSearch("photo".to_owned()));

    for count in [1, 500, 501] {
        state.reduce(ApplicationAction::ScanEvent(ScanEvent::Progress {
            count,
            directory: PathBuf::from(r"C:\Photos"),
        }));
        assert_eq!(state.results, original_page);
        assert_eq!(state.total_results, 1);
        assert!(state.is_busy());
        assert!(state.query_dirty);
    }
}

#[test]
fn cancellation_and_scan_errors_leave_visible_status_and_live_results() {
    let mut state = initialized_state(Mode::Media);
    let result = entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![result.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);
    state.reduce(ApplicationAction::RequestCancellation);
    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::CancelWorker]
    ));
    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Cancelled));
    assert!(!state.is_busy());
    assert!(state.status_message.contains("cancelled"));
    assert_eq!(state.results, vec![result.clone()]);

    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);
    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Failed(
        "database unavailable".to_owned(),
    )));
    assert!(!state.is_busy());
    assert!(state.status_is_error);
    assert!(state.status_message.contains("database unavailable"));
    assert_eq!(state.results, vec![result]);
}

#[test]
fn completed_scan_exposes_bounded_warnings_without_replacing_live_results() {
    let mut state = initialized_state(Mode::Media);
    let result = entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![result.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);
    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Finished(
        ScanResult {
            mode: Mode::Media,
            entries: vec![result.clone()],
            verified_directories: vec![PathBuf::from(r"C:\Photos")],
            unverified_paths: vec![PathBuf::from(r"C:\Restricted")],
            warnings: (0..30).map(|index| format!("warning {index}")).collect(),
        },
    )));

    assert_eq!(state.results, vec![result]);
    assert_eq!(state.warning_messages.len(), super::MAX_VISIBLE_WARNINGS);
    assert_eq!(state.warning_overflow, 6);
    assert!(state.status_message.contains("30 warning"));
    assert!(state.query_dirty);
}

#[test]
fn selected_folder_rescan_is_recursive_while_full_rescan_uses_available_drives() {
    let mut state = initialized_state(Mode::Media);
    let selected = entry(r"C:\Photos\Trip\photo.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![selected],
        total: 1,
    }));
    state.reduce(ApplicationAction::SelectResult(PathBuf::from(
        r"C:\Photos\Trip\photo.jpg",
    )));
    state.reduce(ApplicationAction::RequestFolderRescan);

    let Some(ApplicationEffect::StartScan {
        request: folder_request,
        ..
    }) = state.effects.first()
    else {
        panic!("selected-folder rescan did not request a scan");
    };
    assert_eq!(
        folder_request.scopes,
        vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos\Trip"))]
    );
    activate_queued_scan(&mut state);

    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Finished(
        ScanResult {
            mode: Mode::Media,
            entries: Vec::new(),
            verified_directories: vec![PathBuf::from(r"C:\Photos\Trip")],
            unverified_paths: Vec::new(),
            warnings: Vec::new(),
        },
    )));
    state.reduce(ApplicationAction::RequestFullRescan);
    let Some(ApplicationEffect::StartScan {
        request: full_request,
        ..
    }) = state.effects.first()
    else {
        panic!("full rescan did not request a scan");
    };
    assert_eq!(
        full_request.scopes,
        drives()
            .into_iter()
            .map(ScanScope::Recursive)
            .collect::<Vec<_>>()
    );
}

#[test]
fn selected_tree_folder_rescan_scans_that_folder_recursively() {
    let mut state = initialized_state(Mode::Media);
    let folder = PathBuf::from(r"C:\Photos\Trip");
    state.results_view = ResultsView::FolderTree;
    state.parent_filter = Some(folder.clone());
    state.selection = Some(entry(
        r"C:\Photos\previous-selection.jpg",
        Mode::Media,
        Category::Image,
    ));

    state.reduce(ApplicationAction::RequestFolderRescan);

    let Some(ApplicationEffect::StartScan { request, .. }) = state.effects.first() else {
        panic!("selected tree folder did not request a scan");
    };
    assert_eq!(
        request.scopes,
        vec![ScanScope::Recursive(folder)]
    );
}

#[test]
fn overlapping_scan_and_repair_actions_are_refused() {
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image)],
        total: 1,
    }));
    state.reduce(ApplicationAction::SelectResult(PathBuf::from(
        r"C:\Photos\photo.jpg",
    )));
    state.reduce(ApplicationAction::RequestFullRescan);
    assert!(!state.effects.is_empty());

    state.reduce(ApplicationAction::RequestFullRescan);
    assert!(state.effects.is_empty());
    state.reduce(ApplicationAction::RequestFolderRescan);
    assert!(state.effects.is_empty());
    state.reduce(ApplicationAction::OpenSelectedFile);
    assert!(state.effects.is_empty());
    assert!(state.scan_controls_disabled());
}

#[test]
fn open_actions_use_lossless_selected_paths_and_repair_outcomes_refresh_results() {
    let mut state = initialized_state(Mode::Media);
    let selected = entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![selected.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::SelectResult(selected.full_path.clone()));
    state.reduce(ApplicationAction::OpenSelectedFile);
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::StartRepair(RepairRequest {
            action: RepairAction::OpenFile,
            mode: Mode::Media,
            path: selected.full_path.clone(),
        })]
    );
    state.reduce(ApplicationAction::RequestFullRescan);
    assert!(state.effects.is_empty());

    state.reduce(ApplicationAction::RepairOutcome(
        RepairOutcome::ParentRefreshed {
            parent: selected.parent_folder,
            missing_file: selected.full_path,
            missing_file_removed: true,
            report: Default::default(),
        },
    ));
    assert!(state.query_dirty);
    assert!(!state.is_busy());
}

#[test]
fn missing_file_notice_is_dismissible_and_refreshes_after_commit() {
    let mut state = initialized_state(Mode::Media);
    let missing_file = PathBuf::from(r"C:\Photos\missing.jpg");
    state.query_dirty = false;
    state.start_repair(RepairRequest::open_file(Mode::Media, missing_file.clone()));

    state.reduce(ApplicationAction::RepairOutcome(
        RepairOutcome::ParentRefreshed {
            parent: missing_file.parent().unwrap().to_path_buf(),
            missing_file: missing_file.clone(),
            missing_file_removed: true,
            report: Default::default(),
        },
    ));

    let notice = state.missing_file_notice.as_ref().unwrap();
    assert!(notice.contains(&missing_file.display().to_string()));
    assert!(state.query_dirty);
    assert!(!state.is_busy());

    state.reduce(ApplicationAction::DismissMissingFileNotice);
    assert!(state.missing_file_notice.is_none());
}

#[test]
fn failed_or_cancelled_repairs_do_not_claim_a_confirmed_missing_file() {
    let missing_file = PathBuf::from(r"C:\Photos\missing.jpg");
    let outcomes = [
        RepairOutcome::Failed {
            action: RepairAction::OpenFile,
            path: missing_file.clone(),
            message: "The parent could not be verified.".to_owned(),
        },
        RepairOutcome::Cancelled {
            action: RepairAction::OpenFile,
            path: missing_file.clone(),
        },
    ];

    for outcome in outcomes {
        let mut state = initialized_state(Mode::Media);
        state.query_dirty = false;
        state.start_repair(RepairRequest::open_file(Mode::Media, missing_file.clone()));
        state.reduce(ApplicationAction::RepairOutcome(outcome));

        assert!(state.missing_file_notice.is_none());
        assert!(!state
            .status_message
            .to_ascii_lowercase()
            .contains("deleted"));
        assert!(!state.query_dirty);
        assert!(!state.is_busy());
    }
}

#[test]
fn open_folder_also_uses_the_selected_index_path_and_repair_worker() {
    let mut state = initialized_state(Mode::Docs);
    let selected = entry(r"C:\Documents\report.pdf", Mode::Docs, Category::Document);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![selected.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::SelectResult(selected.full_path.clone()));
    state.reduce(ApplicationAction::OpenSelectedFolder);

    assert_eq!(
        state.effects,
        vec![ApplicationEffect::StartRepair(RepairRequest {
            action: RepairAction::OpenContainingFolder,
            mode: Mode::Docs,
            path: selected.full_path,
        })]
    );
}
