use super::{
    mode_index, mode_label, scan_request, ActiveJob, AdminStatus, ApplicationEffect,
    ApplicationState, RepairAction, RepairOutcome, RepairRequest, ScanEvent, ScanKind, ScanRequest,
    ScanTarget, MAX_VISIBLE_WARNINGS,
};

impl ApplicationState {
    pub(super) fn request_full_scan(&mut self, kind: ScanKind) {
        if self.requires_setup() || self.scan_controls_disabled() {
            return;
        }
        let request =
            match scan_request(self.active_mode, &self.scan_target, &self.available_drives) {
                Ok(request) => request,
                Err(message) => {
                    self.set_status_error(format!("The scan request is invalid: {message}"));
                    return;
                }
            };
        let filter_target = match &self.scan_target {
            ScanTarget::All => None,
            ScanTarget::Custom(path) => Some(ScanTarget::Custom(path.clone())),
        };
        self.request_scan(request, kind, filter_target);
    }

    pub(super) fn request_scan(
        &mut self,
        request: ScanRequest,
        kind: ScanKind,
        filter_target: Option<ScanTarget>,
    ) {
        if self.requires_setup() || self.scan_controls_disabled() {
            return;
        }
        if request.mode != self.active_mode {
            self.set_status_error("The scan request mode does not match the active mode.");
            return;
        }
        if let Some(target) = &filter_target {
            self.align_scan_filters(target);
            self.page_index = 0;
            self.selection = None;
            self.query_dirty = true;
        }
        match self.admin_status.clone() {
            AdminStatus::Elevated => self.queue_scan_start(request, kind),
            AdminStatus::Standard => {
                self.pending_scan = Some(request);
                self.pending_scan_kind = Some(kind);
                self.pending_scan_filter_target = filter_target;
                self.set_status("Choose how to run this scan.");
            }
            AdminStatus::Unknown(message) => self.set_status_error(format!(
                "The scan cannot start because Administrator status is unknown: {message}"
            )),
        }
    }

    pub(super) fn queue_scan_start(&mut self, request: ScanRequest, kind: ScanKind) {
        self.scan_start_pending = true;
        self.effects
            .push(ApplicationEffect::StartScan { request, kind });
    }

    pub(super) fn begin_scan(&mut self, request: ScanRequest, kind: ScanKind) {
        self.active_job = Some(ActiveJob::Scan {
            mode: request.mode,
            kind,
            scopes: request.scopes.clone(),
            count: 0,
            current_directory: None,
            cancel_requested: false,
        });
        self.warning_messages.clear();
        self.warning_overflow = 0;
        self.status_is_error = false;
        self.status_message = format!(
            "Scanning {} mode with the previous live results still available...",
            mode_label(request.mode)
        );
        self.effects.push(ApplicationEffect::SpawnScan(request));
    }

    pub(super) fn start_selected_repair(&mut self, action: RepairAction) {
        if self.requires_setup() || self.scan_controls_disabled() {
            return;
        }
        let Some(selection) = self.selection.as_ref() else {
            self.set_status_error("Select a result before opening it.");
            return;
        };
        let path = selection.full_path.clone();
        let request = match action {
            RepairAction::OpenFile => RepairRequest::open_file(self.active_mode, path),
            RepairAction::OpenWith => RepairRequest::open_with(self.active_mode, path),
            RepairAction::OpenContainingFolder => {
                RepairRequest::open_containing_folder(self.active_mode, path)
            }
            RepairAction::OpenFolder => RepairRequest::open_folder(self.active_mode, path),
        };
        self.start_repair(request);
    }

    pub(super) fn start_repair(&mut self, request: RepairRequest) {
        if self.requires_setup() || self.scan_controls_disabled() {
            return;
        }
        self.missing_file_notice = None;
        self.active_job = Some(ActiveJob::Repair {
            mode: request.mode,
            action: request.action,
            path: request.path.clone(),
            cancel_requested: false,
        });
        self.set_status(match request.action {
            RepairAction::OpenFile => "Opening the selected file...",
            RepairAction::OpenWith => "Starting the Open with chooser...",
            RepairAction::OpenContainingFolder => "Opening the containing folder...",
            RepairAction::OpenFolder => "Opening the folder...",
        });
        self.effects.push(ApplicationEffect::StartRepair(request));
    }

    pub(super) fn handle_scan_event(&mut self, event: ScanEvent) {
        let Some(ActiveJob::Scan { mode, .. }) = self.active_job.as_ref() else {
            return;
        };
        let expected_mode = *mode;

        match event {
            ScanEvent::Progress { count, directory } => {
                if let Some(ActiveJob::Scan {
                    count: current_count,
                    current_directory,
                    ..
                }) = self.active_job.as_mut()
                {
                    *current_count = count;
                    *current_directory = Some(directory);
                }
            }
            ScanEvent::Finished(result) => {
                self.active_job = None;
                if result.mode != expected_mode {
                    self.set_status_error(format!(
                        "The scan returned the wrong mode (expected {}, received {}).",
                        mode_label(expected_mode),
                        mode_label(result.mode)
                    ));
                    return;
                }
                let verified = !result.verified_directories.is_empty();
                if verified {
                    self.mode_scan_state[mode_index(expected_mode)] = true;
                }
                self.warning_overflow = result.warnings.len().saturating_sub(MAX_VISIBLE_WARNINGS);
                self.warning_messages = result
                    .warnings
                    .into_iter()
                    .take(MAX_VISIBLE_WARNINGS)
                    .collect();
                if !verified {
                    self.set_status(format!(
                        "The {} scan target could not be verified; existing index entries were preserved.",
                        mode_label(expected_mode)
                    ));
                } else if !self.warning_messages.is_empty() {
                    self.set_status(format!(
                        "{} scan complete with {} warning(s); the index query is refreshing.",
                        mode_label(expected_mode),
                        self.warning_messages.len() + self.warning_overflow
                    ));
                } else {
                    self.set_status(format!(
                        "{} scan complete; the index query is refreshing.",
                        mode_label(expected_mode)
                    ));
                }
                self.query_dirty = true;
                self.tree_dirty = true;
                if verified {
                    self.expand_ancestors_for_paths(&result.verified_directories);
                }
            }
            ScanEvent::Cancelled => {
                self.active_job = None;
                self.set_status(
                    "Scan cancelled; the previous live index and results were preserved.",
                );
            }
            ScanEvent::Failed(message) => {
                self.active_job = None;
                self.set_status_error(format!("The scan failed: {message}"));
            }
        }
    }

    pub(super) fn handle_repair_outcome(&mut self, outcome: RepairOutcome) {
        let Some(ActiveJob::Repair { mode, .. }) = self.active_job.as_ref() else {
            return;
        };
        let repaired_mode = *mode;
        self.active_job = None;
        match outcome {
            outcome @ (RepairOutcome::Launched { .. } | RepairOutcome::OpenWithFallback { .. }) => {
                self.set_status(outcome.to_string());
            }
            RepairOutcome::ParentRefreshed {
                parent,
                missing_file,
                missing_file_removed,
                report,
            } => {
                self.mode_scan_state[mode_index(repaired_mode)] = true;
                if missing_file_removed {
                    let notice = format!(
                        "This file was deleted or does not exist: '{}'.",
                        missing_file.display()
                    );
                    self.missing_file_notice = Some(notice.clone());
                    self.set_status(notice);
                } else {
                    self.set_status(format!(
                        "Refreshed '{}': {} updated, {} removed. '{}' remains indexed or could not be verified.",
                        parent.display(),
                        report.upserted,
                        report.removed,
                        missing_file.display()
                    ));
                }
                self.query_dirty = true;
                self.tree_dirty = true;
            }
            RepairOutcome::SubtreeRemoved {
                missing_folder,
                missing_file,
                report,
            } => {
                let notice = format!(
                    "This file was deleted or does not exist: '{}'.",
                    missing_file.display()
                );
                self.missing_file_notice = Some(notice.clone());
                self.set_status(format!(
                    "{} Removed {} indexed entries under missing folder '{}'.",
                    notice,
                    report.removed,
                    missing_folder.display()
                ));
                self.query_dirty = true;
                self.tree_dirty = true;
            }
            RepairOutcome::Cancelled { .. } => {
                self.set_status("The open/repair action was cancelled; the index was preserved.");
            }
            RepairOutcome::Failed { message, .. } => {
                self.set_status_error(message);
            }
        }
    }

}
