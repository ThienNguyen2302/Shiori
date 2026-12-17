#[test]
fn first_launch_never_persists_or_scans_without_explicit_consent_and_drives() {
    let mut state = ApplicationState::new(false, Vec::new(), drives(), [false, false]);

    assert!(state.requires_setup());
    state.reduce(ApplicationAction::ConfirmSetup);
    assert!(state.effects.is_empty());
    assert!(!state.consent_given);
    assert!(!state.is_busy());

    state.reduce(ApplicationAction::SetSetupConsent(true));
    state.reduce(ApplicationAction::ConfirmSetup);
    assert!(state.effects.is_empty());
    assert!(!state.consent_given);

    state.reduce(ApplicationAction::ToggleDriveSelection(
        drives()[0].clone(),
        true,
    ));
    state.reduce(ApplicationAction::ConfirmSetup);
    assert_eq!(state.effects.len(), 1);
    assert_eq!(
        state.effects[0],
        ApplicationEffect::PersistSetup {
            selected_drives: vec![drives()[0].clone()],
        }
    );
    assert!(!state.consent_given);
    assert!(state.setup_pending);
}

#[test]
fn setup_confirmation_persists_consent_before_opening_the_scan_prompt() {
    let mut state = ApplicationState::new(false, Vec::new(), drives(), [false, false]);
    state.reduce(ApplicationAction::SetSetupConsent(true));
    state.reduce(ApplicationAction::ToggleDriveSelection(
        drives()[0].clone(),
        true,
    ));
    state.reduce(ApplicationAction::SwitchMode(Mode::Docs));
    state.reduce(ApplicationAction::ConfirmSetup);
    state.reduce(ApplicationAction::SetupPersisted);

    assert!(state.consent_given);
    assert_eq!(state.active_mode, Mode::Docs);
    assert_eq!(state.pending_scan_kind, Some(ScanKind::Full));
    let request = state.pending_scan.as_ref().unwrap();
    assert_eq!(request.mode, Mode::Docs);
    assert_eq!(
        request.scopes,
        drives()
            .into_iter()
            .map(ScanScope::Recursive)
            .collect::<Vec<_>>()
    );
    assert!(state.effects.is_empty());
    assert!(!state.is_busy());

    state.reduce(ApplicationAction::ConfirmStandardScan);
    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::StartScan { request, .. }] if request.mode == Mode::Docs
    ));
    assert_eq!(state.active_job, None);
    assert!(state.scan_start_pending);
}

#[test]
fn standard_scan_and_rescan_wait_for_confirmation_for_both_modes() {
    for (mode, scanned) in [(Mode::Media, false), (Mode::Docs, true)] {
        let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
        state.active_mode = mode;
        state.mode_scan_state[super::mode_index(mode)] = scanned;
        state.admin_status = AdminStatus::Standard;
        state.reduce(ApplicationAction::RequestFullRescan);

        assert!(state.effects.is_empty());
        assert!(!state.is_busy());
        assert_eq!(state.pending_scan.as_ref().unwrap().mode, mode);
        assert_eq!(state.pending_scan_kind, Some(ScanKind::Full));

        let expected = state.pending_scan.clone().unwrap();
        state.reduce(ApplicationAction::ConfirmStandardScan);
        assert!(matches!(
            state.effects.as_slice(),
            [ApplicationEffect::StartScan { request, kind: ScanKind::Full }]
                if request == &expected
        ));
        assert!(state.scan_start_pending);
        assert!(state.pending_scan.is_none());
    }
}

#[test]
fn elevated_scan_starts_without_a_confirmation_prompt_for_each_mode() {
    for mode in [Mode::Media, Mode::Docs] {
        let mut state = initialized_state(mode);
        let expected = ScanRequest {
            mode,
            scopes: drives().into_iter().map(ScanScope::Recursive).collect(),
        };

        state.reduce(ApplicationAction::RequestFullRescan);

        assert!(state.pending_scan.is_none());
        assert!(matches!(
            state.effects.as_slice(),
            [ApplicationEffect::StartScan { request, kind: ScanKind::Full }]
                if request == &expected
        ));
        assert!(state.scan_start_pending);
    }
}

#[test]
fn cancelling_scan_confirmation_drops_the_frozen_request_without_starting() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Standard;
    state.reduce(ApplicationAction::RequestFullRescan);
    assert!(state.pending_scan.is_some());

    state.reduce(ApplicationAction::CancelScanPrompt);

    assert!(state.pending_scan.is_none());
    assert!(state.pending_scan_kind.is_none());
    assert!(state.effects.is_empty());
    assert!(!state.is_busy());
}

#[test]
fn unknown_privilege_status_refuses_to_start_a_scan() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Unknown("injected".to_owned());

    state.reduce(ApplicationAction::RequestFullRescan);

    assert!(state.pending_scan.is_none());
    assert!(state.effects.is_empty());
    assert!(!state.is_busy());
    assert!(state.status_is_error);
    assert!(state.status_message.contains("injected"));
}

#[test]
fn custom_target_filters_align_before_standard_scan_confirmation() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Standard;
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));
    state.drive_filter = Some(drives()[1].clone());
    state.parent_filter = Some(PathBuf::from(r"D:\Old"));
    state.page_index = 4;
    let expected = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))],
    };

    state.reduce(ApplicationAction::RequestFullRescan);
    assert_eq!(state.pending_scan, Some(expected.clone()));
    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(PathBuf::from(r"C:\Photos")));
    assert_eq!(state.page_index, 0);
    assert!(state.query_dirty);

    state.reduce(ApplicationAction::ConfirmStandardScan);
    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(PathBuf::from(r"C:\Photos")));
    assert_eq!(state.page_index, 0);
    assert!(state.query_dirty);
    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::StartScan { request, .. }] if request == &expected
    ));
}

#[test]
fn all_drive_scan_keeps_the_existing_result_filters() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Standard;
    state.drive_filter = Some(drives()[0].clone());
    state.parent_filter = Some(PathBuf::from(r"C:\Photos"));
    state.page_index = 3;
    state.query_dirty = false;

    state.reduce(ApplicationAction::RequestFullRescan);
    state.reduce(ApplicationAction::ConfirmStandardScan);

    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(PathBuf::from(r"C:\Photos")));
    assert_eq!(state.page_index, 3);
    assert!(!state.query_dirty);
}

#[test]
fn selected_folder_rescan_uses_the_same_standard_scan_confirmation() {
    let mut state = ApplicationState::new(true, drives(), drives(), [true, false]);
    state.admin_status = AdminStatus::Standard;
    let selected = entry(r"C:\Photos\Trip\photo.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![selected.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::SelectResult(selected.full_path));

    state.reduce(ApplicationAction::RequestFolderRescan);

    let request = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos\Trip"))],
    };
    assert_eq!(state.pending_scan, Some(request.clone()));
    assert_eq!(state.pending_scan_kind, Some(ScanKind::SelectedFolder));
    assert!(state.effects.is_empty());

    state.reduce(ApplicationAction::ConfirmStandardScan);

    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::StartScan {
            request: started,
            kind: ScanKind::SelectedFolder
        }] if started == &request
    ));
}

#[test]
fn switching_to_an_unscanned_mode_resets_the_page_without_scanning() {
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![entry(r"C:\Photos\photo.jpg", Mode::Media, Category::Image)],
        total: 101,
    }));
    state.reduce(ApplicationAction::NextPage);
    assert_eq!(state.page_index, 1);

    state.reduce(ApplicationAction::SwitchMode(Mode::Docs));

    assert!(state.effects.is_empty());
    assert_eq!(state.active_mode, Mode::Docs);
    assert!(!state.mode_scanned(Mode::Docs));
    assert_eq!(state.page_index, 0);
    assert!(state.selection.is_none());
    assert!(state.results.is_empty());
    assert_eq!(state.total_results, 0);
    assert!(state.query_dirty);
}
