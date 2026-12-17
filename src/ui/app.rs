use super::{
    available_drive_roots, current_user_sid, is_uac_cancelled, mpsc, new_scan_handoff_token,
    relaunch_as_admin, same_path, spawn_repair, spawn_scan_and_reconcile, thread, ActiveJob,
    AdminStatus, App, ApplicationAction, ApplicationEffect, ApplicationState, Arc, AtomicBool,
    Index, Mode, Ordering, Path, PathBuf, QueryPage, RepairOutcome, RepairRequest, ScanEvent,
    ScanKind, ScanRequest, ScanScope, ScanTarget, StartupState, TryRecvError,
    MAX_MESSAGES_PER_FRAME,
};

impl App {
    pub fn new(startup: StartupState, admin_status: AdminStatus) -> Self {
        let mut app = match startup {
            StartupState::Failed(message) => Self::startup_failed(Some(message), None),
            StartupState::Ready(database_path) => match load_index_state(&database_path) {
                Ok((index, state)) => {
                    Self::from_loaded(database_path, index, state, admin_status.clone())
                }
                Err(message) => Self::startup_failed(Some(message), Some(database_path)),
            },
            StartupState::ContinueScan {
                database_path,
                token,
                requester_sid,
                process_sid,
            } => {
                if admin_status != AdminStatus::Elevated {
                    Self::startup_failed(
                        Some(
                            "The elevated scan handoff was rejected because this process is not running as Administrator."
                                .to_owned(),
                        ),
                        Some(database_path),
                    )
                } else {
                    match load_index_state(&database_path) {
                        Ok((mut index, mut state)) => {
                            match index.consume_scan_handoff(&token, &requester_sid, &process_sid) {
                                Ok(request) => {
                                    let filter_target =
                                        match (&state.scan_target, request.scopes.as_slice()) {
                                            (
                                                ScanTarget::Custom(target),
                                                [ScanScope::Recursive(path)],
                                            ) if same_path(target, path) => {
                                                Some(ScanTarget::Custom(path.clone()))
                                            }
                                            _ => None,
                                        };
                                    state.active_mode = request.mode;
                                    let mut app = Self::from_loaded(
                                        database_path,
                                        index,
                                        state,
                                        admin_status.clone(),
                                    );
                                    app.dispatch(ApplicationAction::RequestScan(
                                        request,
                                        ScanKind::Full,
                                        filter_target,
                                    ));
                                    app
                                }
                                Err(error) => Self::startup_failed(
                                    Some(format!(
                                        "The elevated scan handoff could not be validated: {error}"
                                    )),
                                    Some(database_path),
                                ),
                            }
                        }
                        Err(message) => Self::startup_failed(Some(message), Some(database_path)),
                    }
                }
            }
        };
        if let AdminStatus::Unknown(message) = &admin_status {
            app.state.set_status_error(format!(
                "Administrator status could not be detected; Shiori continues normally: {message}"
            ));
        }
        app.state.admin_status = admin_status;
        if app.startup_error.is_none() {
            let _ = app.refresh_query_if_needed();
        }
        app
    }

    pub(super) fn from_loaded(
        database_path: PathBuf,
        index: Index,
        mut state: ApplicationState,
        admin_status: AdminStatus,
    ) -> Self {
        state.admin_status = admin_status;
        Self {
            startup_error: None,
            database_path: Some(database_path),
            index: Some(index),
            state,
            scan_receiver: None,
            repair_receiver: None,
            picker_receiver: None,
            active_cancel: None,
            close_requested: false,
        }
    }

    fn startup_failed(message: Option<String>, database_path: Option<PathBuf>) -> Self {
        Self {
            startup_error: message,
            database_path,
            index: None,
            state: ApplicationState::new(false, Vec::new(), Vec::new(), [false, false]),
            scan_receiver: None,
            repair_receiver: None,
            picker_receiver: None,
            active_cancel: None,
            close_requested: false,
        }
    }

    pub(super) fn dispatch(&mut self, action: ApplicationAction) {
        self.state.reduce(action);
        let effects = std::mem::take(&mut self.state.effects);
        self.execute_effects(effects);
        let _ = self.refresh_query_if_needed();
    }

    fn execute_effects(&mut self, effects: Vec<ApplicationEffect>) {
        for effect in effects {
            match effect {
                ApplicationEffect::PersistSetup { selected_drives } => {
                    let persisted = self.persist_setup(&selected_drives);
                    let follow_up = match persisted {
                        Ok(()) => ApplicationAction::SetupPersisted,
                        Err(message) => ApplicationAction::SetupPersistenceFailed(message),
                    };
                    self.state.reduce(follow_up);
                    let follow_up_effects = std::mem::take(&mut self.state.effects);
                    self.execute_effects(follow_up_effects);
                }
                ApplicationEffect::PickCustomFolder => self.start_custom_folder_picker(),
                ApplicationEffect::PersistScanTarget(target) => {
                    let persisted = match self.index.as_mut() {
                        Some(index) => index
                            .set_scan_target(&target)
                            .map_err(|error| error.to_string()),
                        None => Err("the index is unavailable".to_owned()),
                    };
                    let follow_up = match persisted {
                        Ok(()) => ApplicationAction::ScanTargetPersisted(target),
                        Err(message) => ApplicationAction::ScanTargetPersistenceFailed(message),
                    };
                    self.state.reduce(follow_up);
                    let follow_up_effects = std::mem::take(&mut self.state.effects);
                    self.execute_effects(follow_up_effects);
                }
                ApplicationEffect::StartScan { request, kind } => {
                    self.state.scan_start_pending = false;
                    let query_error = self.refresh_query_if_needed();
                    self.state.begin_scan(request, kind);
                    if let Some(message) = query_error {
                        self.state.set_status_error(format!(
                            "The scan started, but the filtered results could not refresh: {message}"
                        ));
                    }
                    let follow_up_effects = std::mem::take(&mut self.state.effects);
                    self.execute_effects(follow_up_effects);
                }
                ApplicationEffect::SpawnScan(request) => self.start_scan_worker(request),
                ApplicationEffect::StartRepair(request) => self.start_repair_worker(request),
                ApplicationEffect::CancelWorker => {
                    if let Some(cancel) = self.active_cancel.as_ref() {
                        cancel.store(true, Ordering::SeqCst);
                    }
                }
                ApplicationEffect::RelaunchAdmin(request) => {
                    let follow_up = self.launch_elevated_scan(request);
                    self.state.reduce(follow_up);
                    let follow_up_effects = std::mem::take(&mut self.state.effects);
                    self.execute_effects(follow_up_effects);
                }
            }
        }
    }

    fn launch_elevated_scan(&mut self, request: ScanRequest) -> ApplicationAction {
        let requester_sid = match current_user_sid() {
            Ok(sid) => sid,
            Err(error) => {
                return ApplicationAction::AdminRelaunchFailed(format!(
                    "the current Windows user SID could not be read: {error}"
                ));
            }
        };
        let token = match new_scan_handoff_token() {
            Ok(token) => token,
            Err(error) => {
                return ApplicationAction::AdminRelaunchFailed(format!(
                    "a one-time handoff token could not be generated: {error}"
                ));
            }
        };
        let save_result = match self.index.as_mut() {
            Some(index) => index
                .save_scan_handoff(&token, &requester_sid, &request)
                .map_err(|error| error.to_string()),
            None => Err("the local index is unavailable".to_owned()),
        };
        if let Err(message) = save_result {
            return ApplicationAction::AdminRelaunchFailed(format!(
                "the scan handoff could not be saved: {message}"
            ));
        }

        match relaunch_as_admin(&token, &requester_sid) {
            Ok(()) => ApplicationAction::AdminRelaunchSucceeded,
            Err(error) => {
                let cancelled = is_uac_cancelled(&error);
                let failure = if cancelled {
                    "UAC was cancelled".to_owned()
                } else {
                    format!("UAC launch failed: {error}")
                };
                let cleanup = match self.index.as_mut() {
                    Some(index) => match index.discard_scan_handoff(&token) {
                        Ok(true) => Ok(()),
                        Ok(false) => Err("the pending handoff token was not found".to_owned()),
                        Err(error) => Err(error.to_string()),
                    },
                    None => Err("the local index is unavailable".to_owned()),
                };
                match (cancelled, cleanup) {
                    (true, Ok(())) => ApplicationAction::AdminRelaunchCancelled,
                    (false, Ok(())) => ApplicationAction::AdminRelaunchFailed(failure),
                    (_, Err(cleanup_error)) => ApplicationAction::AdminRelaunchFailed(format!(
                        "{failure}; pending handoff cleanup failed: {cleanup_error}"
                    )),
                }
            }
        }
    }

    fn persist_setup(&mut self, selected_drives: &[PathBuf]) -> Result<(), String> {
        let index = self
            .index
            .as_mut()
            .ok_or_else(|| "the index is unavailable".to_owned())?;
        index
            .set_consent_and_selected_drives(true, selected_drives)
            .map_err(|error| error.to_string())
    }

    fn start_custom_folder_picker(&mut self) {
        let (sender, receiver) = mpsc::channel();
        match thread::Builder::new()
            .name("shiori-folder-picker".to_owned())
            .spawn(move || {
                let _ = sender.send(crate::picker::pick_folder());
            }) {
            Ok(_) => self.picker_receiver = Some(receiver),
            Err(error) => self
                .state
                .reduce(ApplicationAction::CustomPickerFailed(error.to_string())),
        }
    }

    fn start_scan_worker(&mut self, request: ScanRequest) {
        let Some(database_path) = self.database_path.clone() else {
            self.state
                .reduce(ApplicationAction::ScanEvent(ScanEvent::Failed(
                    "the database path is unavailable".to_owned(),
                )));
            return;
        };
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_receiver = Some(receiver);
        self.active_cancel = Some(Arc::clone(&cancel));
        let _worker = spawn_scan_and_reconcile(request, database_path, sender, cancel);
    }

    fn start_repair_worker(&mut self, request: RepairRequest) {
        let Some(database_path) = self.database_path.clone() else {
            self.state
                .reduce(ApplicationAction::RepairOutcome(RepairOutcome::Failed {
                    action: request.action,
                    path: request.path.clone(),
                    message: "The database path is unavailable.".to_owned(),
                }));
            return;
        };
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.repair_receiver = Some(receiver);
        self.active_cancel = Some(Arc::clone(&cancel));
        let _worker = spawn_repair(request, database_path, sender, cancel);
    }

    fn refresh_query_if_needed(&mut self) -> Option<String> {
        if self.state.is_busy() {
            return None;
        }
        let mut failure = None;
        for _ in 0..2 {
            if !self.state.query_dirty {
                break;
            }
            let filter = self.state.query_filter();
            let result = match self.index.as_ref() {
                Some(index) => index.query(filter).map_err(|error| error.to_string()),
                None => Err("the index is unavailable".to_owned()),
            };
            match result {
                Ok(page) => self.state.reduce(ApplicationAction::PageLoaded(page)),
                Err(message) => {
                    failure = Some(message.clone());
                    self.state
                        .reduce(ApplicationAction::PageLoadFailed(message));
                }
            }
        }
        failure.or_else(|| self.refresh_folder_tree_if_needed())
    }

    fn refresh_folder_tree_if_needed(&mut self) -> Option<String> {
        if self.state.is_busy() {
            return None;
        }
        let mut failure = None;
        if self.state.tree_dirty {
            let filter = self.state.tree_filter();
            match self
                .index
                .as_ref()
                .map(|index| index.folder_summaries(&filter))
            {
                Some(Ok(summaries)) => {
                    self.state
                        .reduce(ApplicationAction::FolderSummariesLoaded(summaries));
                }
                Some(Err(error)) => {
                    failure = Some(error.to_string());
                    self.state
                        .reduce(ApplicationAction::FolderSummariesLoaded(Vec::new()));
                }
                None => {
                    failure = Some("the index is unavailable".to_owned());
                    self.state
                        .reduce(ApplicationAction::FolderSummariesLoaded(Vec::new()));
                }
            }
        }
        for (folder, offset) in self.state.folder_child_loads() {
            let mut filter = self.state.tree_filter();
            filter.offset = offset;
            let result = match self.index.as_ref() {
                Some(index) => index
                    .folder_children(&filter, &folder)
                    .map_err(|error| error.to_string()),
                None => Err("the index is unavailable".to_owned()),
            };
            let page = match result {
                Ok(page) => page,
                Err(message) => {
                    if failure.is_none() {
                        failure = Some(message);
                    }
                    QueryPage {
                        entries: Vec::new(),
                        total: 0,
                    }
                }
            };
            self.state.reduce(ApplicationAction::FolderChildrenLoaded {
                folder,
                offset,
                page,
            });
        }
        failure
    }

    pub(super) fn drain_worker_messages(&mut self, context: &egui::Context) {
        let mut received = false;
        let mut hit_message_limit = false;
        let mut scan_events = Vec::new();
        let mut scan_terminal = false;
        let mut scan_disconnected = false;
        if let Some(receiver) = self.scan_receiver.as_ref() {
            for _ in 0..MAX_MESSAGES_PER_FRAME {
                match receiver.try_recv() {
                    Ok(event) => {
                        received = true;
                        if !matches!(&event, ScanEvent::Progress { .. }) {
                            scan_terminal = true;
                        }
                        scan_events.push(event);
                        if scan_terminal {
                            break;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        scan_disconnected = true;
                        break;
                    }
                }
            }
            hit_message_limit |= !scan_terminal && scan_events.len() >= MAX_MESSAGES_PER_FRAME;
        }
        if scan_terminal || scan_disconnected {
            self.scan_receiver = None;
            self.active_cancel = None;
        }
        for event in scan_events {
            self.dispatch(ApplicationAction::ScanEvent(event));
        }
        if scan_disconnected && self.state.is_busy() {
            self.dispatch(ApplicationAction::ScanWorkerClosed);
        }

        let mut repair_outcomes = Vec::new();
        let mut repair_terminal = false;
        let mut repair_disconnected = false;
        if let Some(receiver) = self.repair_receiver.as_ref() {
            match receiver.try_recv() {
                Ok(outcome) => {
                    received = true;
                    repair_terminal = true;
                    repair_outcomes.push(outcome);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => repair_disconnected = true,
            }
        }
        if repair_terminal || repair_disconnected {
            self.repair_receiver = None;
            self.active_cancel = None;
        }
        for outcome in repair_outcomes {
            self.dispatch(ApplicationAction::RepairOutcome(outcome));
        }
        if repair_disconnected && self.state.is_busy() {
            self.dispatch(ApplicationAction::RepairWorkerClosed);
        }

        if received || self.state.is_busy() || hit_message_limit {
            context.request_repaint();
        }
    }

    pub(super) fn drain_picker_messages(&mut self) {
        let action = match self.picker_receiver.as_ref() {
            Some(receiver) => match receiver.try_recv() {
                Ok(Ok(Some(path))) => Some(ApplicationAction::CustomPicked(path)),
                Ok(Ok(None)) => Some(ApplicationAction::CustomPickerCancelled),
                Ok(Err(message)) => Some(ApplicationAction::CustomPickerFailed(message)),
                Err(TryRecvError::Disconnected) => Some(ApplicationAction::CustomPickerFailed(
                    "the picker thread stopped without returning a result".to_owned(),
                )),
                Err(TryRecvError::Empty) => None,
            },
            None => return,
        };
        if let Some(action) = action {
            self.picker_receiver = None;
            self.dispatch(action);
        }
    }
}

fn load_index_state(database_path: &Path) -> Result<(Index, ApplicationState), String> {
    let index = Index::open(database_path)
        .map_err(|error| format!("The local index could not be opened: {error}"))?;
    let consent_given = index
        .consent_given()
        .map_err(|error| format!("Consent could not be read: {error}"))?;
    let selected_drives = index
        .selected_drives()
        .map_err(|error| format!("The selected drives could not be read: {error}"))?;
    let scan_target = index
        .scan_target()
        .map_err(|error| format!("The scan target could not be read: {error}"))?
        .unwrap_or(ScanTarget::All);
    let media_scanned = index
        .scan_state(Mode::Media)
        .map_err(|error| format!("Media scan state could not be read: {error}"))?
        .is_some();
    let docs_scanned = index
        .scan_state(Mode::Docs)
        .map_err(|error| format!("Docs scan state could not be read: {error}"))?
        .is_some();
    let mut state = ApplicationState::new(
        consent_given,
        selected_drives,
        available_drive_roots(),
        [media_scanned, docs_scanned],
    );
    state.scan_target = scan_target.clone();
    state.align_scan_filters(&scan_target);
    Ok((index, state))
}
