use super::{
    mode_label, path_key, same_path, set_path_membership, ActiveJob, ApplicationAction,
    ApplicationEffect, ApplicationState, RepairAction, RepairRequest, ResultsView, ScanKind,
    ScanRequest, ScanScope, ScanTarget, PAGE_SIZE,
};

impl ApplicationState {
    pub(super) fn reduce(&mut self, action: ApplicationAction) {
        self.effects.clear();
        if self.pending_scan.is_some()
            && !matches!(
                &action,
                ApplicationAction::ConfirmStandardScan
                    | ApplicationAction::ConfirmAdminScan
                    | ApplicationAction::CancelScanPrompt
            )
        {
            return;
        }
        if self.admin_relaunch_pending
            && !matches!(
                &action,
                ApplicationAction::AdminRelaunchSucceeded
                    | ApplicationAction::AdminRelaunchCancelled
                    | ApplicationAction::AdminRelaunchFailed(_)
            )
        {
            return;
        }
        match action {
            ApplicationAction::SetSetupConsent(consent) => {
                if !self.setup_pending {
                    self.setup_consent = consent;
                }
            }
            ApplicationAction::ToggleDriveSelection(drive, selected) => {
                if self.setup_pending {
                    return;
                }
                set_path_membership(&mut self.draft_selected_drives, drive, selected);
            }
            ApplicationAction::ConfirmSetup => {
                if self.setup_pending || self.consent_given {
                    return;
                }
                if !self.setup_consent {
                    self.set_status_error(
                        "Confirm the local-only indexing consent before starting a scan.",
                    );
                    return;
                }
                if self.draft_selected_drives.is_empty() {
                    self.set_status_error("Select at least one drive before starting a scan.");
                    return;
                }
                self.setup_pending = true;
                self.effects.push(ApplicationEffect::PersistSetup {
                    selected_drives: self.draft_selected_drives.clone(),
                });
                self.set_status("Saving consent and drive selection...");
            }
            ApplicationAction::SetupPersisted => {
                if !self.setup_pending {
                    return;
                }
                self.setup_pending = false;
                self.consent_given = true;
                self.selected_drives = self.draft_selected_drives.clone();
                self.set_status("Local-only consent and drive selection saved.");
                self.request_full_scan(ScanKind::Full);
            }
            ApplicationAction::SetupPersistenceFailed(message) => {
                self.setup_pending = false;
                self.set_status_error(format!(
                    "The setup could not be saved. Nothing was scanned: {message}"
                ));
            }
            ApplicationAction::ChooseAll => {
                self.request_scan_target_persistence(ScanTarget::All);
            }
            ApplicationAction::RequestCustomPicker => {
                if self.requires_setup() || self.scan_controls_disabled() {
                    return;
                }
                self.custom_picker_pending = true;
                self.effects.push(ApplicationEffect::PickCustomFolder);
            }
            ApplicationAction::CustomPicked(path) => {
                if !self.custom_picker_pending {
                    return;
                }
                self.custom_picker_pending = false;
                self.request_scan_target_persistence(ScanTarget::Custom(path));
            }
            ApplicationAction::CustomPickerCancelled => {
                self.custom_picker_pending = false;
            }
            ApplicationAction::CustomPickerFailed(message) => {
                self.custom_picker_pending = false;
                self.set_status_error(format!("The folder picker failed: {message}"));
            }
            ApplicationAction::ScanTargetPersisted(target) => {
                if self.pending_scan_target.as_ref() != Some(&target) {
                    return;
                }
                self.pending_scan_target = None;
                self.apply_scan_target(target);
                self.request_full_scan(ScanKind::Full);
            }
            ApplicationAction::ScanTargetPersistenceFailed(message) => {
                if self.pending_scan_target.take().is_none() {
                    return;
                }
                self.set_status_error(format!("The scan target could not be saved: {message}"));
            }
            ApplicationAction::SwitchMode(mode) => {
                if mode == self.active_mode || self.scan_controls_disabled() {
                    return;
                }
                self.active_mode = mode;
                self.category_filter = None;
                self.parent_filter = None;
                self.expanded_folders.clear();
                self.results.clear();
                self.total_results = 0;
                self.invalidate_query();
                self.set_status(format!(
                    "{} mode selected. It will not scan automatically.",
                    mode_label(mode)
                ));
            }
            ApplicationAction::SetSearch(search) => {
                self.search = search;
                self.invalidate_query();
            }
            ApplicationAction::SetCategory(category) => {
                self.category_filter = category;
                self.invalidate_query();
            }
            ApplicationAction::SetDriveFilter(drive) => {
                self.drive_filter = drive;
                self.invalidate_query();
            }
            ApplicationAction::SetParentFilter(parent) => {
                self.parent_filter = parent;
                self.invalidate_query();
            }
            ApplicationAction::SetMonthFilter { year, month } => {
                self.month_year = year;
                self.month_number = month;
                self.month_filter_error = match self.parsed_month_filter() {
                    Some(_) => None,
                    None if self.month_year.is_empty() && self.month_number.is_empty() => None,
                    None => {
                        Some("Enter a four-digit year and a month from 01 through 12.".to_owned())
                    }
                };
                self.invalidate_query();
            }
            ApplicationAction::ClearFilters => {
                self.search.clear();
                self.category_filter = None;
                self.drive_filter = None;
                self.parent_filter = None;
                self.month_year.clear();
                self.month_number.clear();
                self.month_filter_error = None;
                self.invalidate_query();
            }
            ApplicationAction::PreviousPage => {
                if self.page_index > 0 {
                    self.page_index -= 1;
                    self.selection = None;
                    self.query_dirty = true;
                }
            }
            ApplicationAction::NextPage => {
                let next_offset = self
                    .page_index
                    .saturating_add(1)
                    .saturating_mul(u64::from(PAGE_SIZE));
                if next_offset < self.total_results {
                    self.page_index += 1;
                    self.selection = None;
                    self.query_dirty = true;
                }
            }
            ApplicationAction::PageLoaded(page) => {
                let selection_path = self.selection.as_ref().map(|entry| entry.full_path.clone());
                self.results = page.entries;
                self.total_results = page.total;
                let last_page = self.last_page_index();
                if self.page_index > last_page {
                    self.page_index = last_page;
                    self.query_dirty = true;
                } else {
                    self.query_dirty = false;
                }
                self.selection = selection_path.and_then(|path| {
                    self.results
                        .iter()
                        .find(|entry| same_path(&entry.full_path, &path))
                        .cloned()
                });
            }
            ApplicationAction::PageLoadFailed(message) => {
                self.query_dirty = false;
                self.set_status_error(format!("The index query failed: {message}"));
            }
            ApplicationAction::SelectResult(path) => {
                self.selection = self
                    .results
                    .iter()
                    .chain(
                        self.folder_child_pages
                            .values()
                            .flat_map(|page| page.entries.iter()),
                    )
                    .find(|entry| same_path(&entry.full_path, &path))
                    .cloned();
            }
            ApplicationAction::RequestFullRescan => {
                self.request_full_scan(ScanKind::Full);
            }
            ApplicationAction::RequestFolderRescan => {
                if self.requires_setup() || self.scan_controls_disabled() {
                    return;
                }
                let selected_folder = (self.results_view == ResultsView::FolderTree)
                    .then(|| self.parent_filter.clone())
                    .flatten();
                let Some(parent) = selected_folder.or_else(|| {
                    self.selection
                        .as_ref()
                        .map(|entry| entry.parent_folder.clone())
                }) else {
                    self.set_status_error("Select a file or folder before rescanning.");
                    return;
                };
                let request = ScanRequest {
                    mode: self.active_mode,
                    scopes: vec![ScanScope::Recursive(parent)],
                };
                self.request_scan(request, ScanKind::SelectedFolder, None);
            }
            ApplicationAction::RequestScan(request, kind, filter_target) => {
                self.request_scan(request, kind, filter_target);
            }
            ApplicationAction::ConfirmStandardScan => {
                let Some(request) = self.pending_scan.take() else {
                    return;
                };
                let Some(kind) = self.pending_scan_kind.take() else {
                    self.pending_scan_filter_target = None;
                    self.set_status_error("The pending scan confirmation is incomplete.");
                    return;
                };
                self.pending_scan_filter_target = None;
                self.queue_scan_start(request, kind);
            }
            ApplicationAction::ConfirmAdminScan => {
                let Some(request) = self.pending_scan.take() else {
                    return;
                };
                self.pending_scan_kind = None;
                self.pending_scan_filter_target = None;
                self.admin_relaunch_pending = true;
                self.effects.push(ApplicationEffect::RelaunchAdmin(request));
                self.set_status("Requesting Administrator permission for this scan...");
            }
            ApplicationAction::CancelScanPrompt => {
                self.pending_scan = None;
                self.pending_scan_kind = None;
                self.pending_scan_filter_target = None;
                self.set_status("Scan confirmation cancelled; no scan was started.");
            }
            ApplicationAction::OpenSelectedFile => {
                self.start_selected_repair(RepairAction::OpenFile);
            }
            ApplicationAction::OpenSelectedWith => {
                self.start_selected_repair(RepairAction::OpenWith);
            }
            ApplicationAction::OpenSelectedFolder => {
                self.start_selected_repair(RepairAction::OpenContainingFolder);
            }
            ApplicationAction::OpenFilterFolder => {
                if self.requires_setup() || self.scan_controls_disabled() {
                    return;
                }
                let Some(folder) = self.parent_filter.clone() else {
                    self.set_status_error("Select a folder in the tree before opening it.");
                    return;
                };
                self.start_repair(RepairRequest::open_folder(self.active_mode, folder));
            }
            ApplicationAction::SelectTreeFolder(path) => {
                if self.parent_filter_is(&path) {
                    self.toggle_folder_expanded(&path);
                } else {
                    self.expanded_folders.insert(path_key(&path));
                    self.parent_filter = Some(path);
                    self.invalidate_query();
                }
            }
            ApplicationAction::ToggleTreeFolder(path) => self.toggle_folder_expanded(&path),
            ApplicationAction::LoadMoreFolderChildren(folder) => {
                self.folder_child_more.push(folder);
            }
            ApplicationAction::FolderSummariesLoaded(summaries) => {
                self.load_folder_summaries(summaries);
            }
            ApplicationAction::FolderChildrenLoaded {
                folder,
                offset,
                page,
            } => self.store_folder_child_page(&folder, offset, page),
            ApplicationAction::SetResultsView(view) => self.results_view = view,
            ApplicationAction::AdminRelaunchSucceeded => {
                self.admin_relaunch_pending = false;
                self.close_after_relaunch = true;
                self.set_status("The elevated scan is starting; this window will close.");
            }
            ApplicationAction::AdminRelaunchCancelled => {
                self.admin_relaunch_pending = false;
                self.set_status("UAC was cancelled; Shiori continues without starting the scan.");
            }
            ApplicationAction::AdminRelaunchFailed(message) => {
                self.admin_relaunch_pending = false;
                self.set_status_error(format!("The elevated scan could not start: {message}"));
            }
            ApplicationAction::RequestCancellation => {
                let Some(job) = self.active_job.as_mut() else {
                    return;
                };
                let cancel_requested = match job {
                    ActiveJob::Scan {
                        cancel_requested, ..
                    }
                    | ActiveJob::Repair {
                        cancel_requested, ..
                    } => cancel_requested,
                };
                if *cancel_requested {
                    return;
                }
                *cancel_requested = true;
                self.effects.push(ApplicationEffect::CancelWorker);
                self.set_status("Cancellation requested; waiting for the worker to stop...");
            }
            ApplicationAction::ScanEvent(event) => self.handle_scan_event(event),
            ApplicationAction::RepairOutcome(outcome) => self.handle_repair_outcome(outcome),
            ApplicationAction::DismissMissingFileNotice => {
                self.missing_file_notice = None;
            }
            ApplicationAction::ScanWorkerClosed => {
                if matches!(&self.active_job, Some(ActiveJob::Scan { .. })) {
                    self.active_job = None;
                    self.set_status_error(
                        "The scan worker stopped before sending a terminal event.",
                    );
                }
            }
            ApplicationAction::RepairWorkerClosed => {
                if matches!(&self.active_job, Some(ActiveJob::Repair { .. })) {
                    self.active_job = None;
                    self.set_status_error(
                        "The repair worker stopped before sending a terminal outcome.",
                    );
                }
            }
        }
    }
}
