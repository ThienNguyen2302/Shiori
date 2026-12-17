#[test]
fn custom_picker_persists_folder_and_aligns_filters_after_success() {
    let mut state = initialized_state(Mode::Media);
    state.drive_filter = Some(drives()[1].clone());
    state.parent_filter = Some(PathBuf::from(r"D:\Old"));
    state.page_index = 3;
    state.query_dirty = false;
    let folder = PathBuf::from(r"C:\Photos\Summer");
    let target = ScanTarget::Custom(folder.clone());

    state.reduce(ApplicationAction::RequestCustomPicker);
    assert_eq!(state.effects, vec![ApplicationEffect::PickCustomFolder]);

    state.reduce(ApplicationAction::CustomPicked(folder.clone()));
    assert_eq!(state.scan_target, ScanTarget::All);
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::PersistScanTarget(target.clone())]
    );

    state.reduce(ApplicationAction::ScanTargetPersisted(target));

    assert_eq!(state.scan_target, ScanTarget::Custom(folder.clone()));
    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(folder));
    assert_eq!(state.page_index, 0);
    assert!(state.query_dirty);
}

#[test]
fn custom_picker_drive_root_sets_no_parent_filter() {
    let mut state = initialized_state(Mode::Media);
    let root = drives()[1].clone();
    let target = ScanTarget::Custom(root.clone());

    state.reduce(ApplicationAction::RequestCustomPicker);
    state.reduce(ApplicationAction::CustomPicked(root.clone()));
    state.reduce(ApplicationAction::ScanTargetPersisted(target));

    assert_eq!(state.scan_target, ScanTarget::Custom(root.clone()));
    assert_eq!(state.drive_filter, Some(root));
    assert_eq!(state.parent_filter, None);
    assert_eq!(state.page_index, 0);
    assert!(state.query_dirty);
}

#[test]
fn cancelling_custom_picker_leaves_target_filters_page_and_status_unchanged() {
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));
    state.drive_filter = Some(drives()[0].clone());
    state.parent_filter = Some(PathBuf::from(r"C:\Photos"));
    state.page_index = 2;
    state.query_dirty = false;
    state.status_message = "Keep this status".to_owned();

    state.reduce(ApplicationAction::RequestCustomPicker);
    state.reduce(ApplicationAction::CustomPickerCancelled);

    assert_eq!(
        state.scan_target,
        ScanTarget::Custom(PathBuf::from(r"C:\Photos"))
    );
    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(PathBuf::from(r"C:\Photos")));
    assert_eq!(state.page_index, 2);
    assert!(!state.query_dirty);
    assert_eq!(state.status_message, "Keep this status");
    assert!(!state.status_is_error);
}

#[test]
fn custom_picker_failure_is_visible_without_changing_the_confirmed_target() {
    let mut state = initialized_state(Mode::Media);
    let target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));
    state.scan_target = target.clone();
    state.drive_filter = Some(drives()[0].clone());
    state.parent_filter = Some(PathBuf::from(r"C:\Photos"));

    state.reduce(ApplicationAction::RequestCustomPicker);
    state.reduce(ApplicationAction::CustomPickerFailed("injected".to_owned()));

    assert_eq!(state.scan_target, target);
    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(PathBuf::from(r"C:\Photos")));
    assert!(state.status_is_error);
    assert!(state.status_message.contains("injected"));
}

#[test]
fn target_persistence_failure_keeps_the_previous_target_and_filters() {
    let mut state = initialized_state(Mode::Media);
    state.drive_filter = Some(drives()[1].clone());
    state.parent_filter = Some(PathBuf::from(r"D:\Old"));
    state.page_index = 3;
    let folder = PathBuf::from(r"C:\Photos\Summer");

    state.reduce(ApplicationAction::RequestCustomPicker);
    state.reduce(ApplicationAction::CustomPicked(folder.clone()));
    state.reduce(ApplicationAction::ScanTargetPersistenceFailed(
        "injected".to_owned(),
    ));

    assert_eq!(state.scan_target, ScanTarget::All);
    assert_eq!(state.drive_filter, Some(drives()[1].clone()));
    assert_eq!(state.parent_filter, Some(PathBuf::from(r"D:\Old")));
    assert_eq!(state.page_index, 3);
    assert!(state.status_is_error);
    assert!(state.status_message.contains("injected"));
}

#[test]
fn choosing_all_persists_then_requests_all_available_roots() {
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));

    state.reduce(ApplicationAction::ChooseAll);
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::PersistScanTarget(ScanTarget::All)]
    );

    state.reduce(ApplicationAction::ScanTargetPersisted(ScanTarget::All));
    assert_eq!(state.scan_target, ScanTarget::All);
    let [ApplicationEffect::StartScan { request, kind }] = state.effects.as_slice() else {
        panic!("choosing All did not start a full scan");
    };
    assert_eq!(*kind, ScanKind::Full);
    assert_eq!(
        request.scopes,
        vec![
            ScanScope::Recursive(drives()[0].clone()),
            ScanScope::Recursive(drives()[1].clone()),
        ]
    );
}

#[test]
fn all_scan_with_no_available_roots_reports_error_without_starting() {
    let mut state = initialized_state(Mode::Media);
    state.available_drives.clear();

    state.reduce(ApplicationAction::RequestFullRescan);

    assert!(state.effects.is_empty());
    assert!(state.status_is_error);
    assert!(state.status_message.contains("no available drive roots"));
}

#[test]
fn rescan_with_invalid_custom_target_reports_error_without_fallback() {
    let invalid = PathBuf::from(r"Photos\Relative");
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(invalid.clone());

    state.reduce(ApplicationAction::RequestFullRescan);

    assert!(state.effects.is_empty());
    assert_eq!(state.scan_target, ScanTarget::Custom(invalid));
    assert!(state.status_is_error);
    assert!(state.status_message.contains("scan request is invalid"));
}

#[test]
fn scan_with_no_verified_targets_reports_preserved_index() {
    let mut state = initialized_state(Mode::Media);
    let scan_state_before = state.mode_scanned(Mode::Media);
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);

    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Finished(
        ScanResult {
            mode: Mode::Media,
            entries: Vec::new(),
            verified_directories: Vec::new(),
            unverified_paths: vec![PathBuf::from(r"C:\Gone")],
            warnings: Vec::new(),
        },
    )));

    assert_eq!(state.mode_scanned(Mode::Media), scan_state_before);
    assert!(state
        .status_message
        .contains("existing index entries were preserved"));
}

#[test]
fn selecting_a_loaded_tree_file_outside_the_results_page() {
    let mut state = initialized_state(Mode::Media);
    let page_entry = entry(r"C:\Photos\page.jpg", Mode::Media, Category::Image);
    let tree_entry = entry(r"C:\Photos\Trip\tree.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![page_entry],
        total: 2,
    }));
    state.store_folder_child_page(
        &tree_entry.parent_folder,
        0,
        QueryPage {
            entries: vec![tree_entry.clone()],
            total: 1,
        },
    );

    state.reduce(ApplicationAction::SelectResult(
        tree_entry.full_path.clone(),
    ));

    assert_eq!(state.selection, Some(tree_entry));
}

fn state_with_selected_photo() -> (ApplicationState, Entry) {
    let mut state = initialized_state(Mode::Media);
    let selected = entry(r"C:\Photos\Trip\photo.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![selected.clone()],
        total: PAGE_SIZE as u64 * 2,
    }));
    state.reduce(ApplicationAction::SelectResult(selected.full_path.clone()));
    (state, selected)
}

#[test]
fn selecting_a_new_tree_folder_filters_expands_and_resets_the_page() {
    let (mut state, _) = state_with_selected_photo();
    state.reduce(ApplicationAction::NextPage);
    state.query_dirty = false;
    let folder = PathBuf::from(r"C:\Photos");

    state.reduce(ApplicationAction::SelectTreeFolder(folder.clone()));

    assert_eq!(state.parent_filter, Some(folder.clone()));
    assert!(state.folder_is_expanded(&folder));
    assert_eq!(state.page_index, 0);
    assert!(state.selection.is_none());
    assert!(state.query_dirty);
    assert!(state.effects.is_empty());
}

#[test]
fn selecting_the_active_tree_folder_only_toggles_its_expansion() {
    let mut state = initialized_state(Mode::Media);
    let folder = PathBuf::from(r"C:\Photos");
    state.reduce(ApplicationAction::SelectTreeFolder(folder.clone()));
    state.query_dirty = false;

    state.reduce(ApplicationAction::SelectTreeFolder(folder.clone()));
    assert!(!state.folder_is_expanded(&folder));
    assert_eq!(state.parent_filter, Some(folder.clone()));
    assert!(!state.query_dirty);

    state.reduce(ApplicationAction::SelectTreeFolder(folder.clone()));
    assert!(state.folder_is_expanded(&folder));
    assert!(!state.query_dirty);
}

#[test]
fn tree_arrows_and_view_switches_do_not_change_the_query() {
    let (mut state, selected) = state_with_selected_photo();
    state.reduce(ApplicationAction::NextPage);
    state.reduce(ApplicationAction::SelectResult(selected.full_path.clone()));
    state.query_dirty = false;
    let folder = PathBuf::from(r"C:\Photos\Trip");

    state.reduce(ApplicationAction::ToggleTreeFolder(folder.clone()));
    assert!(state.folder_is_expanded(&folder));
    state.reduce(ApplicationAction::ToggleTreeFolder(folder.clone()));
    assert!(!state.folder_is_expanded(&folder));
    state.reduce(ApplicationAction::SetResultsView(ResultsView::FlatList));
    assert_eq!(state.results_view, ResultsView::FlatList);

    assert!(state.parent_filter.is_none());
    assert_eq!(state.page_index, 1);
    assert!(!state.query_dirty);
    assert_eq!(state.selection, Some(selected));
    assert!(state.effects.is_empty());
}

#[test]
fn open_with_and_filter_folder_actions_start_repair_requests() {
    let (mut state, selected) = state_with_selected_photo();
    state.reduce(ApplicationAction::OpenSelectedWith);
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::StartRepair(RepairRequest {
            action: RepairAction::OpenWith,
            mode: Mode::Media,
            path: selected.full_path,
        })]
    );

    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::OpenFilterFolder);
    assert!(state.effects.is_empty());
    assert!(state.status_is_error);

    let folder = PathBuf::from(r"C:\Photos");
    state.reduce(ApplicationAction::SetParentFilter(Some(folder.clone())));
    state.reduce(ApplicationAction::OpenFilterFolder);
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::StartRepair(RepairRequest {
            action: RepairAction::OpenFolder,
            mode: Mode::Media,
            path: folder,
        })]
    );
}

#[test]
fn administrator_choice_carries_the_frozen_scan_request() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Standard;
    state.reduce(ApplicationAction::RequestFullRescan);
    let request = state.pending_scan.clone().unwrap();

    state.reduce(ApplicationAction::ConfirmAdminScan);

    assert_eq!(
        state.effects,
        vec![ApplicationEffect::RelaunchAdmin(request)]
    );
    assert!(state.admin_relaunch_pending);
    assert!(state.pending_scan.is_none());
}

#[test]
fn admin_relaunch_outcomes_close_only_after_the_elevated_process_starts() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Standard;
    state.reduce(ApplicationAction::RequestFullRescan);
    state.reduce(ApplicationAction::ConfirmAdminScan);
    state.reduce(ApplicationAction::AdminRelaunchCancelled);
    assert!(!state.close_after_relaunch);
    assert!(!state.status_is_error);
    assert!(!state.admin_relaunch_pending);

    state.reduce(ApplicationAction::RequestFullRescan);
    state.reduce(ApplicationAction::ConfirmAdminScan);
    state.reduce(ApplicationAction::AdminRelaunchFailed("denied".to_owned()));
    assert!(!state.close_after_relaunch);
    assert!(state.status_is_error);
    assert!(state.status_message.contains("denied"));

    state.reduce(ApplicationAction::RequestFullRescan);
    state.reduce(ApplicationAction::ConfirmAdminScan);
    state.reduce(ApplicationAction::AdminRelaunchSucceeded);
    assert!(state.close_after_relaunch);
    assert!(!state.admin_relaunch_pending);
}
