#[test]
fn compact_folder_chain_merges_single_child_folders_without_files() {
    let photo = entry(
        r"C:\Photos\2024\Trip\photo.jpg",
        Mode::Media,
        Category::Image,
    );
    let roots = build_folder_tree(
        &[summary(r"C:\Photos\2024\Trip", 1)],
        std::slice::from_ref(&photo),
    );
    let (label, deepest) = compact_folder_chain(&roots[0]);

    assert_eq!(deepest.path, PathBuf::from(r"C:\Photos\2024\Trip"));
    assert_eq!(deepest.files.len(), 1);
    assert!(label.ends_with("Trip"));
    assert!(label.contains("Photos"));
}

#[test]
fn scan_completion_expands_target_and_its_ancestors() {
    let mut state = initialized_state(Mode::Media);
    state.expand_ancestors_for_paths(&[PathBuf::from(r"C:\Photos\2024\Trip")]);

    for folder in [
        r"C:\",
        r"C:\Photos",
        r"C:\Photos\2024",
        r"C:\Photos\2024\Trip",
    ] {
        assert!(
            state.folder_is_expanded(Path::new(folder)),
            "{folder} should be expanded"
        );
    }
    assert!(!state.folder_is_expanded(Path::new(r"D:\")));
}

#[test]
fn filter_change_expands_ancestors_of_visible_results() {
    let mut state = initialized_state(Mode::Media);
    state.expand_on_refresh = true;
    state.load_folder_summaries(vec![
        summary(r"C:\", 0),
        summary(r"C:\Photos", 0),
        summary(r"C:\Photos\2024", 0),
        summary(r"C:\Photos\2024\Trip", 1),
    ]);

    assert!(state.folder_is_expanded(Path::new(r"C:\Photos\2024")));
    assert!(!state.folder_is_expanded(Path::new(r"C:\Photos\2024\Trip")));
    assert!(!state.expand_on_refresh);
}

#[test]
fn unrelated_refresh_keeps_user_collapsed_folder_collapsed() {
    let mut state = initialized_state(Mode::Media);
    let summaries = vec![summary(r"C:\Photos\2024\Trip", 1)];
    state.expand_on_refresh = true;
    state.load_folder_summaries(summaries.clone());
    assert!(state.folder_is_expanded(Path::new(r"C:\Photos\2024")));

    state.toggle_folder_expanded(Path::new(r"C:\Photos\2024"));
    state.load_folder_summaries(summaries);

    assert!(!state.folder_is_expanded(Path::new(r"C:\Photos\2024")));
}

#[test]
fn cancel_button_and_popup_close_signal_worker_and_disable_duplicates() {
    for from_popup in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("index.sqlite");
        let index = crate::index::Index::open(&database).unwrap();
        let mut app = App::from_loaded(
            database,
            index,
            initialized_state(Mode::Media),
            AdminStatus::Elevated,
        );
        let cancel = Arc::new(AtomicBool::new(false));
        app.active_cancel = Some(Arc::clone(&cancel));
        app.state.active_job = Some(ActiveJob::Scan {
            mode: Mode::Media,
            kind: ScanKind::Full,
            scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))],
            count: 0,
            current_directory: None,
            cancel_requested: false,
        });

        let action = if from_popup {
            scan_popup_close_action(false).unwrap()
        } else {
            ApplicationAction::RequestCancellation
        };
        app.dispatch(action);
        assert!(cancel.load(Ordering::SeqCst));
        assert!(!app.state.scan_cancel_controls_enabled());

        app.state.reduce(ApplicationAction::RequestCancellation);
        assert!(app.state.effects.is_empty());
        assert!(app.state.is_busy());
    }
}

#[test]
fn scan_worker_closing_without_terminal_event_clears_the_job() {
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);

    state.reduce(ApplicationAction::ScanWorkerClosed);

    assert!(!state.is_busy());
    assert!(state.status_is_error);
    assert!(state
        .status_message
        .contains("stopped before sending a terminal event"));
}

#[test]
fn scan_popup_close_maps_to_cancellation_only_when_closed() {
    assert!(matches!(
        scan_popup_close_action(false),
        Some(ApplicationAction::RequestCancellation)
    ));
    assert!(scan_popup_close_action(true).is_none());
}

#[test]
fn scan_cancellation_keeps_progress_until_worker_terminal_event() {
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);

    state.reduce(ApplicationAction::RequestCancellation);
    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::CancelWorker]
    ));
    assert!(state.is_busy());
    assert!(!state.scan_cancel_controls_enabled());

    state.reduce(ApplicationAction::RequestCancellation);
    assert!(state.effects.is_empty());
    assert!(state.is_busy());
    assert!(!state.scan_cancel_controls_enabled());

    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Cancelled));
    assert!(!state.is_busy());
    assert!(state.status_message.contains("preserved"));
}

#[test]
fn elevated_scan_retains_exact_unicode_request_scopes() {
    let mut state = initialized_state(Mode::Media);
    let path = PathBuf::from(r"C:\Photos\Été");
    state.reduce(ApplicationAction::RequestScan(
        ScanRequest {
            mode: Mode::Media,
            scopes: vec![ScanScope::Recursive(path.clone())],
        },
        ScanKind::Full,
        Some(ScanTarget::Custom(path.clone())),
    ));
    activate_queued_scan(&mut state);

    assert!(matches!(
        &state.active_job,
        Some(ActiveJob::Scan { scopes, .. })
            if scopes == &vec![ScanScope::Recursive(path)]
    ));
}
