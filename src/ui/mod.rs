use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::admin::{current_user_sid, is_uac_cancelled, new_scan_handoff_token, relaunch_as_admin};
use crate::folder_tree::{build_folder_tree, FolderTreeNode};
use crate::format::{format_modified, format_size};
use crate::index::{FolderSummary, Index, QueryFilter, QueryPage};
use crate::paths::{available_drive_roots, drive_root, path_key};
use crate::repair::{spawn_repair, RepairAction, RepairOutcome, RepairRequest};
use crate::scan_menu::{self, ScanMenuAction, ScanMenuItem};
use crate::scan_target::{scan_request, ScanTarget};
use crate::scanner::{
    spawn_scan_and_reconcile, Category, Entry, Mode, ScanEvent, ScanRequest, ScanScope,
};
use crate::theme;

const PAGE_SIZE: u32 = 100;
const MAX_MESSAGES_PER_FRAME: usize = 256;
const MAX_VISIBLE_WARNINGS: usize = 24;
const TREE_INDENT: f32 = 16.0;
const ERROR_COLOR: egui::Color32 = theme::ERROR;
const SPLIT_ROW_MIN_WIDTH: f32 = 760.0;
const SCAN_GROUP_WIDTH: f32 = 320.0;
const RESULTS_PAGINATION_WIDTH: f32 = 300.0;
const SEARCH_MIN_WIDTH: f32 = 200.0;
const SEARCH_MAX_WIDTH: f32 = 280.0;
// Approximate width of the non-search filter controls, so the search field can grow into the rest.
const FILTER_CONTROLS_RESERVED_WIDTH: f32 = 560.0;
const CONSENT_COPY: &str = "Shiori indexes file metadata locally on this device only. \
It never uploads files or index data. It does not move, modify, copy, or delete your \
original files; indexed originals remain unchanged.";

pub enum StartupState {
    Ready(PathBuf),
    ContinueScan {
        database_path: PathBuf,
        token: String,
        requester_sid: String,
        process_sid: String,
    },
    Failed(String),
}

/// Privilege level of the running process, detected once at startup.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AdminStatus {
    Elevated,
    Standard,
    Unknown(String),
}

impl AdminStatus {
    pub fn from_detection(detected: io::Result<bool>) -> Self {
        match detected {
            Ok(true) => Self::Elevated,
            Ok(false) => Self::Standard,
            Err(error) => Self::Unknown(error.to_string()),
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Elevated => "Administrator",
            Self::Standard => "Standard user",
            Self::Unknown(_) => "Privilege unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ResultsView {
    FolderTree,
    FlatList,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScanKind {
    Full,
    SelectedFolder,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ActiveJob {
    Scan {
        mode: Mode,
        kind: ScanKind,
        scopes: Vec<ScanScope>,
        count: u64,
        current_directory: Option<PathBuf>,
        cancel_requested: bool,
    },
    Repair {
        mode: Mode,
        action: RepairAction,
        path: PathBuf,
        cancel_requested: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ApplicationEffect {
    PersistSetup {
        selected_drives: Vec<PathBuf>,
    },
    PickCustomFolder,
    PersistScanTarget(ScanTarget),
    StartScan {
        request: ScanRequest,
        kind: ScanKind,
    },
    SpawnScan(ScanRequest),
    StartRepair(RepairRequest),
    CancelWorker,
    RelaunchAdmin(ScanRequest),
}

#[derive(Clone, Debug)]
enum ApplicationAction {
    SetSetupConsent(bool),
    ToggleDriveSelection(PathBuf, bool),
    ConfirmSetup,
    SetupPersisted,
    SetupPersistenceFailed(String),
    ChooseAll,
    RequestCustomPicker,
    CustomPicked(PathBuf),
    CustomPickerCancelled,
    CustomPickerFailed(String),
    ScanTargetPersisted(ScanTarget),
    ScanTargetPersistenceFailed(String),
    SwitchMode(Mode),
    SetSearch(String),
    SetCategory(Option<Category>),
    SetDriveFilter(Option<PathBuf>),
    SetParentFilter(Option<PathBuf>),
    SetMonthFilter {
        year: String,
        month: String,
    },
    ClearFilters,
    PreviousPage,
    NextPage,
    PageLoaded(QueryPage),
    PageLoadFailed(String),
    SelectResult(PathBuf),
    RequestFullRescan,
    RequestFolderRescan,
    RequestScan(ScanRequest, ScanKind, Option<ScanTarget>),
    ConfirmStandardScan,
    ConfirmAdminScan,
    CancelScanPrompt,
    OpenSelectedFile,
    OpenSelectedWith,
    OpenSelectedFolder,
    OpenFilterFolder,
    SelectTreeFolder(PathBuf),
    ToggleTreeFolder(PathBuf),
    LoadMoreFolderChildren(PathBuf),
    FolderSummariesLoaded(Vec<FolderSummary>),
    FolderChildrenLoaded {
        folder: PathBuf,
        offset: u64,
        page: QueryPage,
    },
    SetResultsView(ResultsView),
    AdminRelaunchSucceeded,
    AdminRelaunchCancelled,
    AdminRelaunchFailed(String),
    RequestCancellation,
    ScanEvent(ScanEvent),
    RepairOutcome(RepairOutcome),
    DismissMissingFileNotice,
    ScanWorkerClosed,
    RepairWorkerClosed,
}

struct ApplicationState {
    consent_given: bool,
    selected_drives: Vec<PathBuf>,
    draft_selected_drives: Vec<PathBuf>,
    available_drives: Vec<PathBuf>,
    scan_target: ScanTarget,
    pending_scan_target: Option<ScanTarget>,
    custom_picker_pending: bool,
    pending_scan: Option<ScanRequest>,
    pending_scan_kind: Option<ScanKind>,
    pending_scan_filter_target: Option<ScanTarget>,
    scan_start_pending: bool,
    admin_relaunch_pending: bool,
    setup_consent: bool,
    setup_pending: bool,
    mode_scan_state: [bool; 2],
    active_mode: Mode,
    search: String,
    category_filter: Option<Category>,
    drive_filter: Option<PathBuf>,
    parent_filter: Option<PathBuf>,
    month_year: String,
    month_number: String,
    month_filter_error: Option<String>,
    page_index: u64,
    results: Vec<Entry>,
    total_results: u64,
    selection: Option<Entry>,
    active_job: Option<ActiveJob>,
    query_dirty: bool,
    missing_file_notice: Option<String>,
    status_message: String,
    status_is_error: bool,
    warning_messages: Vec<String>,
    warning_overflow: usize,
    results_view: ResultsView,
    expanded_folders: HashSet<Vec<u8>>,
    folder_summaries: Vec<FolderSummary>,
    folder_child_pages: HashMap<Vec<u8>, FolderChildPage>,
    folder_child_more: Vec<PathBuf>,
    tree_dirty: bool,
    expand_on_refresh: bool,
    admin_status: AdminStatus,
    close_after_relaunch: bool,
    effects: Vec<ApplicationEffect>,
}

/// Files directly inside one folder, loaded page by page for the Folder Tree.
#[derive(Default)]
struct FolderChildPage {
    entries: Vec<Entry>,
    total: u64,
}

impl ApplicationState {
    fn new(
        consent_given: bool,
        selected_drives: Vec<PathBuf>,
        available_drives: Vec<PathBuf>,
        mode_scan_state: [bool; 2],
    ) -> Self {
        Self {
            consent_given,
            draft_selected_drives: selected_drives.clone(),
            selected_drives,
            available_drives,
            scan_target: ScanTarget::All,
            pending_scan_target: None,
            custom_picker_pending: false,
            pending_scan: None,
            pending_scan_kind: None,
            pending_scan_filter_target: None,
            scan_start_pending: false,
            admin_relaunch_pending: false,
            setup_consent: false,
            setup_pending: false,
            mode_scan_state,
            active_mode: Mode::Media,
            search: String::new(),
            category_filter: None,
            drive_filter: None,
            parent_filter: None,
            month_year: String::new(),
            month_number: String::new(),
            month_filter_error: None,
            page_index: 0,
            results: Vec::new(),
            total_results: 0,
            selection: None,
            active_job: None,
            query_dirty: true,
            missing_file_notice: None,
            status_message: if consent_given {
                "Ready. No scan starts automatically.".to_owned()
            } else {
                "Choose drives and confirm local-only indexing to begin.".to_owned()
            },
            status_is_error: false,
            warning_messages: Vec::new(),
            warning_overflow: 0,
            results_view: ResultsView::FolderTree,
            expanded_folders: HashSet::new(),
            folder_summaries: Vec::new(),
            folder_child_pages: HashMap::new(),
            folder_child_more: Vec::new(),
            tree_dirty: true,
            expand_on_refresh: true,
            admin_status: AdminStatus::Standard,
            close_after_relaunch: false,
            effects: Vec::new(),
        }
    }

    fn folder_is_expanded(&self, path: &Path) -> bool {
        self.expanded_folders.contains(&path_key(path))
    }

    fn toggle_folder_expanded(&mut self, path: &Path) {
        let key = path_key(path);
        if !self.expanded_folders.remove(&key) {
            self.expanded_folders.insert(key);
        }
    }

    /// Expands the ancestors of `path` up to its drive root, optionally including `path`.
    fn expand_path_chain(&mut self, path: &Path, include_self: bool) {
        let root = drive_root(path);
        for ancestor in path.ancestors() {
            if ancestor.as_os_str().is_empty() {
                break;
            }
            if include_self || ancestor != path {
                self.expanded_folders.insert(path_key(ancestor));
            }
            if ancestor == root.as_path() {
                break;
            }
        }
    }

    fn expand_ancestors_for_paths(&mut self, paths: &[PathBuf]) {
        for path in paths {
            self.expand_path_chain(path, true);
        }
    }

    /// Expands the ancestors of every folder with matching files, plus the active folder filter.
    fn expand_for_refresh(&mut self) {
        let targets: Vec<PathBuf> = self
            .folder_summaries
            .iter()
            .filter(|summary| summary.matching_files > 0)
            .map(|summary| summary.path.clone())
            .collect();
        for target in &targets {
            self.expand_path_chain(target, false);
        }
        if let Some(parent) = self.parent_filter.clone() {
            self.expand_path_chain(&parent, true);
        }
    }

    fn load_folder_summaries(&mut self, summaries: Vec<FolderSummary>) {
        self.folder_summaries = summaries;
        self.folder_child_pages.clear();
        self.folder_child_more.clear();
        self.tree_dirty = false;
        if self.expand_on_refresh {
            self.expand_for_refresh();
            self.expand_on_refresh = false;
        }
    }

    /// Returns `(folder, offset)` for each expanded folder whose files are not yet loaded,
    /// plus each folder the user asked to load more files for.
    fn folder_child_loads(&mut self) -> Vec<(PathBuf, u64)> {
        let mut loads = Vec::new();
        for summary in &self.folder_summaries {
            if summary.matching_files == 0
                || !self.expanded_folders.contains(&summary.path_key)
                || self.folder_child_pages.contains_key(&summary.path_key)
            {
                continue;
            }
            loads.push((summary.path.clone(), 0));
        }
        for folder in std::mem::take(&mut self.folder_child_more) {
            let loaded = self
                .folder_child_pages
                .get(&path_key(&folder))
                .map_or(0, |cached| cached.entries.len() as u64);
            loads.push((folder, loaded));
        }
        loads
    }

    fn store_folder_child_page(&mut self, folder: &Path, offset: u64, page: QueryPage) {
        let cached = self.folder_child_pages.entry(path_key(folder)).or_default();
        if offset == 0 {
            cached.entries = page.entries;
        } else {
            cached.entries.extend(page.entries);
        }
        cached.total = page.total;
    }

    fn loaded_folder_entries(&self) -> Vec<Entry> {
        self.folder_child_pages
            .values()
            .flat_map(|page| page.entries.iter().cloned())
            .collect()
    }

    fn folder_has_more_files(&self, folder: &Path) -> bool {
        self.folder_child_pages
            .get(&path_key(folder))
            .is_some_and(|page| (page.entries.len() as u64) < page.total)
    }

    fn parent_filter_is(&self, path: &Path) -> bool {
        self.parent_filter
            .as_deref()
            .is_some_and(|active| same_path(active, path))
    }

    fn requires_setup(&self) -> bool {
        !self.consent_given
    }

    fn is_busy(&self) -> bool {
        self.active_job.is_some()
    }

    fn scan_controls_disabled(&self) -> bool {
        self.is_busy()
            || self.setup_pending
            || self.custom_picker_pending
            || self.pending_scan_target.is_some()
            || self.pending_scan.is_some()
            || self.scan_start_pending
            || self.admin_relaunch_pending
            || self.close_after_relaunch
    }

    fn scan_cancel_controls_enabled(&self) -> bool {
        matches!(
            &self.active_job,
            Some(ActiveJob::Scan {
                cancel_requested: false,
                ..
            })
        )
    }

    fn mode_scanned(&self, mode: Mode) -> bool {
        self.mode_scan_state[mode_index(mode)]
    }

    fn draft_drive_selected(&self, drive: &Path) -> bool {
        contains_path(&self.draft_selected_drives, drive)
    }

    fn result_selected(&self, entry: &Entry) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|selection| same_path(&selection.full_path, &entry.full_path))
    }

    fn filter_drives(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for path in self
            .selected_drives
            .iter()
            .chain(self.available_drives.iter())
        {
            if !contains_path(&paths, path) {
                paths.push(path.clone());
            }
        }
        paths
    }

    fn query_filter(&self) -> QueryFilter {
        let mut filter = QueryFilter::new(self.active_mode);
        filter.search = (!self.search.is_empty()).then(|| self.search.clone());
        filter.category = self.category_filter;
        filter.drive = self.drive_filter.clone();
        filter.parent_folder = self.parent_filter.clone();
        filter.modified_month = self.parsed_month_filter();
        filter.limit = PAGE_SIZE;
        filter.offset = self.page_index.saturating_mul(u64::from(PAGE_SIZE));
        filter
    }

    /// The Folder Tree is independent of the flat-list page, so it always starts at offset zero.
    fn tree_filter(&self) -> QueryFilter {
        let mut filter = self.query_filter();
        filter.offset = 0;
        filter
    }

    fn parsed_month_filter(&self) -> Option<(i32, u32)> {
        if self.month_year.is_empty() && self.month_number.is_empty() {
            return None;
        }
        let year = self.month_year.parse::<i32>().ok()?;
        let month = self.month_number.parse::<u32>().ok()?;
        ((1..=9999).contains(&year) && (1..=12).contains(&month)).then_some((year, month))
    }

    fn request_scan_target_persistence(&mut self, target: ScanTarget) {
        if self.requires_setup() || self.scan_controls_disabled() {
            return;
        }
        if matches!(&target, ScanTarget::Custom(_)) {
            if let Err(message) = scan_request(self.active_mode, &target, &[]) {
                self.set_status_error(format!("The selected scan target is invalid: {message}"));
                return;
            }
        }
        self.pending_scan_target = Some(target.clone());
        self.effects
            .push(ApplicationEffect::PersistScanTarget(target));
    }

    fn apply_scan_target(&mut self, target: ScanTarget) {
        self.scan_target = target.clone();
        self.align_scan_filters(&target);
        match target {
            ScanTarget::All => {
                self.set_status("Scan target set to all available drives.");
            }
            ScanTarget::Custom(_) => self.set_status("Custom scan target saved."),
        }
        self.invalidate_query();
    }

    fn align_scan_filters(&mut self, target: &ScanTarget) {
        match target {
            ScanTarget::All => {
                self.drive_filter = None;
                self.parent_filter = None;
            }
            ScanTarget::Custom(path) => {
                let drive = drive_root(path);
                self.drive_filter = Some(drive.clone());
                self.parent_filter = (!same_path(path, &drive)).then(|| path.clone());
            }
        }
    }

    fn request_full_scan(&mut self, kind: ScanKind) {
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

    fn request_scan(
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

    fn queue_scan_start(&mut self, request: ScanRequest, kind: ScanKind) {
        self.scan_start_pending = true;
        self.effects
            .push(ApplicationEffect::StartScan { request, kind });
    }

    fn begin_scan(&mut self, request: ScanRequest, kind: ScanKind) {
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

    fn reduce(&mut self, action: ApplicationAction) {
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
                let Some(parent) = self
                    .selection
                    .as_ref()
                    .map(|entry| entry.parent_folder.clone())
                else {
                    self.set_status_error("Select a result before rescanning its folder.");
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

    fn start_selected_repair(&mut self, action: RepairAction) {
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

    fn start_repair(&mut self, request: RepairRequest) {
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

    fn handle_scan_event(&mut self, event: ScanEvent) {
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

    fn handle_repair_outcome(&mut self, outcome: RepairOutcome) {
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

    fn invalidate_query(&mut self) {
        self.page_index = 0;
        self.selection = None;
        self.query_dirty = true;
        self.tree_dirty = true;
        self.expand_on_refresh = true;
    }

    fn last_page_index(&self) -> u64 {
        if self.total_results == 0 {
            0
        } else {
            (self.total_results - 1) / u64::from(PAGE_SIZE)
        }
    }

    fn set_status(&mut self, message: impl Into<String>) {
        self.status_message = message.into();
        self.status_is_error = false;
    }

    fn set_status_error(&mut self, message: impl Into<String>) {
        self.status_message = message.into();
        self.status_is_error = true;
    }
}

pub struct App {
    startup_error: Option<String>,
    database_path: Option<PathBuf>,
    index: Option<Index>,
    state: ApplicationState,
    scan_receiver: Option<Receiver<ScanEvent>>,
    repair_receiver: Option<Receiver<RepairOutcome>>,
    picker_receiver: Option<Receiver<Result<Option<PathBuf>, String>>>,
    active_cancel: Option<Arc<AtomicBool>>,
    close_requested: bool,
}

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

    fn from_loaded(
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

    fn dispatch(&mut self, action: ApplicationAction) {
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

    fn drain_worker_messages(&mut self, context: &egui::Context) {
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

    fn drain_picker_messages(&mut self) {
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

fn mode_index(mode: Mode) -> usize {
    match mode {
        Mode::Media => 0,
        Mode::Docs => 1,
    }
}

fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Media => "Media",
        Mode::Docs => "Docs",
    }
}

fn category_label(category: Category) -> &'static str {
    match category {
        Category::Image => "Image",
        Category::Video => "Video",
        Category::Document => "Document",
    }
}

fn contains_path(paths: &[PathBuf], candidate: &Path) -> bool {
    let key = path_key(candidate);
    paths.iter().any(|path| path_key(path) == key)
}

fn same_path(left: &Path, right: &Path) -> bool {
    path_key(left) == path_key(right)
}

fn set_path_membership(paths: &mut Vec<PathBuf>, path: PathBuf, selected: bool) {
    if selected {
        if !contains_path(paths, &path) {
            paths.push(path);
        }
    } else {
        paths.retain(|existing| !same_path(existing, &path));
    }
}

fn draw_top_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    show_modes: bool,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.heading("Shiori");
        if show_modes {
            ui.separator();
            for mode in [Mode::Media, Mode::Docs] {
                if ui
                    .add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                        ui.selectable_label(state.active_mode == mode, mode_label(mode))
                    })
                    .inner
                    .clicked()
                {
                    actions.push(ApplicationAction::SwitchMode(mode));
                }
            }
        }
        draw_admin_status(ui, &state.admin_status);
    });
}

fn draw_scan_confirmation(
    context: &egui::Context,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    if state.pending_scan.is_none() {
        return;
    }

    let mut open = true;
    egui::Window::new("Confirm scan")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(context, |ui| {
            ui.set_min_width(260.0);
            ui.label("Choose how to run this scan:");
            ui.add_space(8.0);
            ui.vertical_centered_justified(|ui| {
                if ui.button("Full Scan (Administrator)").clicked() {
                    actions.push(ApplicationAction::ConfirmAdminScan);
                }
                ui.add_space(4.0);
                if ui.button("Standard Scan").clicked() {
                    actions.push(ApplicationAction::ConfirmStandardScan);
                }
                ui.add_space(4.0);
                if ui.button("Cancel").clicked() {
                    actions.push(ApplicationAction::CancelScanPrompt);
                }
            });
        });
    if !open {
        actions.push(ApplicationAction::CancelScanPrompt);
    }
}

fn scan_popup_close_action(open: bool) -> Option<ApplicationAction> {
    (!open).then_some(ApplicationAction::RequestCancellation)
}

fn draw_scan_progress_popup(
    context: &egui::Context,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let Some(ActiveJob::Scan {
        mode,
        scopes,
        count,
        current_directory,
        cancel_requested,
        ..
    }) = &state.active_job
    else {
        return;
    };

    let target = scopes
        .iter()
        .map(|scope| match scope {
            ScanScope::Recursive(path) | ScanScope::Direct(path) => path.display().to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    let cancel_enabled = state.scan_cancel_controls_enabled();
    let mut open = true;
    egui::Window::new("Scanning")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(context, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("Scanning {} mode", mode_label(*mode)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(cancel_enabled, egui::Button::new("X"))
                        .clicked()
                    {
                        open = false;
                    }
                });
            });
            ui.label(format!("Target: {target}"));
            // The scanner reports no total, so the bar pulses instead of showing a percentage.
            let pulse = (ui.input(|input| input.time).sin() * 0.5 + 0.5) as f32;
            ui.add(egui::ProgressBar::new(pulse).animate(true));
            ui.label(format!("{count} entries/directories visited."));
            ui.label(format!(
                "Current directory: {}",
                current_directory
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "starting".to_owned())
            ));
            if *cancel_requested {
                ui.label("Cancelling; waiting for the scan to stop...");
            }
            if ui
                .add_enabled(cancel_enabled, egui::Button::new("Cancel"))
                .clicked()
            {
                open = false;
            }
        });
    if let Some(action) = scan_popup_close_action(open) {
        actions.push(action);
    }
    context.request_repaint();
}

fn draw_missing_file_notice(
    context: &egui::Context,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let Some(notice) = state.missing_file_notice.as_deref() else {
        return;
    };

    let mut open = true;
    egui::Window::new("File no longer available")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(context, |ui| {
            ui.label(notice);
            if ui.button("Dismiss").clicked() {
                actions.push(ApplicationAction::DismissMissingFileNotice);
            }
        });
    if !open {
        actions.push(ApplicationAction::DismissMissingFileNotice);
    }
}

fn draw_admin_status(ui: &mut egui::Ui, status: &AdminStatus) {
    match status {
        AdminStatus::Elevated => {
            ui.colored_label(egui::Color32::from_rgb(40, 140, 70), status.label());
        }
        AdminStatus::Standard => {
            ui.label(status.label());
        }
        AdminStatus::Unknown(message) => {
            ui.colored_label(ERROR_COLOR, status.label())
                .on_hover_text(message.as_str());
        }
    }
}

fn draw_status_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    show_message: bool,
    show_results: bool,
) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(state.admin_status.label());
        if show_results {
            ui.separator();
            ui.label(page_summary(state));
        }
        ui.separator();
        ui.label(match &state.active_job {
            Some(ActiveJob::Scan { .. }) => "Scanning",
            Some(ActiveJob::Repair { .. }) => "Opening",
            None => "Idle",
        });
        if show_message {
            ui.separator();
            let text = egui::RichText::new(state.status_message.as_str());
            let text = if state.status_is_error {
                text.color(ERROR_COLOR)
            } else {
                text
            };
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(state.status_message.as_str());
            });
        }
    });
}

fn page_summary(state: &ApplicationState) -> String {
    let (current, last) = if state.total_results == 0 {
        (0, 0)
    } else {
        (state.page_index + 1, state.last_page_index() + 1)
    };
    format!(
        "{} result(s) | page {current} of {last}",
        state.total_results
    )
}

fn draw_warnings(ui: &mut egui::Ui, state: &ApplicationState) {
    if state.warning_messages.is_empty() {
        return;
    }
    ui.collapsing(
        format!(
            "Warnings ({})",
            state.warning_messages.len() + state.warning_overflow
        ),
        |ui| {
            for warning in &state.warning_messages {
                ui.label(warning.as_str());
            }
            if state.warning_overflow > 0 {
                ui.label(format!(
                    "…and {} additional warning(s).",
                    state.warning_overflow
                ));
            }
        },
    );
}

fn draw_setup(ui: &mut egui::Ui, state: &ApplicationState, actions: &mut Vec<ApplicationAction>) {
    ui.heading("First-run setup");
    ui.label(CONSENT_COPY);
    ui.separator();
    ui.label(format!(
        "The first scan will index only {} files. Use the mode switch in the top bar to change it.",
        mode_label(state.active_mode)
    ));

    let mut consent = state.setup_consent;
    if ui
        .checkbox(
            &mut consent,
            "I consent to local-only metadata indexing under the terms above.",
        )
        .changed()
    {
        actions.push(ApplicationAction::SetSetupConsent(consent));
    }

    ui.heading("Select drives");
    if state.available_drives.is_empty() {
        ui.colored_label(ERROR_COLOR, "No drive roots are currently available.");
    } else {
        for drive in &state.available_drives {
            let mut selected = state.draft_drive_selected(drive);
            if ui
                .checkbox(&mut selected, drive.display().to_string())
                .changed()
            {
                actions.push(ApplicationAction::ToggleDriveSelection(
                    drive.clone(),
                    selected,
                ));
            }
        }
    }

    let ready =
        state.setup_consent && !state.draft_selected_drives.is_empty() && !state.setup_pending;
    if ui
        .add_enabled(
            ready,
            egui::Button::new(format!(
                "Confirm and start {} scan",
                mode_label(state.active_mode)
            )),
        )
        .clicked()
    {
        actions.push(ApplicationAction::ConfirmSetup);
    }
    ui.label("Consent and drive choices are persisted only after this confirmation.");
}

fn draw_main(ui: &mut egui::Ui, state: &ApplicationState, actions: &mut Vec<ApplicationAction>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let control_height = (ui.available_height() * 0.42)
            .clamp(56.0, 210.0)
            .min(ui.available_height());
        egui::ScrollArea::vertical()
            .max_height(control_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                draw_scan_filter_bar(ui, state, actions);
                draw_worker_controls(ui, state, actions);
            });
    });
    draw_warnings(ui, state);
    ui.add_space(4.0);
    draw_results_toolbar(ui, state, actions);
    ui.separator();
    theme::card_frame().show(ui, |ui| {
        draw_results(ui, state, actions);
    });
}

fn draw_scan_filter_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    draw_split_row(
        ui,
        actions,
        SCAN_GROUP_WIDTH,
        |ui, actions| draw_filter_controls(ui, state, actions),
        |ui, actions| draw_scan_group(ui, state, actions),
    );
    draw_folder_scope_strip(ui, state, actions);
    if let Some(error) = &state.month_filter_error {
        ui.colored_label(ERROR_COLOR, error.as_str());
    }
}

fn draw_split_row(
    ui: &mut egui::Ui,
    actions: &mut Vec<ApplicationAction>,
    right_width: f32,
    add_left: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
    add_right: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
) {
    let row_height = ui.spacing().interact_size.y;

    if ui.available_width() < SPLIT_ROW_MIN_WIDTH {
        ui.vertical(|ui| {
            add_left(ui, actions);
            let row_width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, row_height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| add_right(ui, actions),
            );
        });
        return;
    }

    ui.horizontal(|ui| {
        let left_width =
            (ui.available_width() - right_width - ui.spacing().item_spacing.x).max(0.0);
        ui.allocate_ui(egui::vec2(left_width, 0.0), |ui| {
            ui.horizontal_wrapped(|ui| add_left(ui, actions));
        });
        ui.allocate_ui_with_layout(
            egui::vec2(right_width, row_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| add_right(ui, actions),
        );
    });
}

fn draw_filter_controls(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let mut search = state.search.clone();
    let mut year = state.month_year.clone();
    let mut month = state.month_number.clone();
    let search_width = (ui.available_width() - FILTER_CONTROLS_RESERVED_WIDTH)
        .clamp(SEARCH_MIN_WIDTH, SEARCH_MAX_WIDTH);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(
                egui::TextEdit::singleline(&mut search)
                    .desired_width(search_width)
                    .hint_text("Name, extension, or path"),
            )
            .changed()
        {
            actions.push(ApplicationAction::SetSearch(search));
        }

        let categories: &[Category] = match state.active_mode {
            Mode::Media => &[Category::Image, Category::Video],
            Mode::Docs => &[Category::Document],
        };
        egui::ComboBox::from_label("Type")
            .selected_text(state.category_filter.map(category_label).unwrap_or("All"))
            .width(78.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.category_filter.is_none(), "All")
                    .clicked()
                {
                    actions.push(ApplicationAction::SetCategory(None));
                }
                for category in categories {
                    if ui
                        .selectable_label(
                            state.category_filter == Some(*category),
                            category_label(*category),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetCategory(Some(*category)));
                    }
                }
            });

        let drives = state.filter_drives();
        let selected_drive = state
            .drive_filter
            .as_ref()
            .map(|drive| drive.display().to_string())
            .unwrap_or_else(|| "All drives".to_owned());
        egui::ComboBox::from_label("Drive")
            .selected_text(selected_drive)
            .width(84.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.drive_filter.is_none(), "All drives")
                    .clicked()
                {
                    actions.push(ApplicationAction::SetDriveFilter(None));
                }
                for drive in drives {
                    let selected = state
                        .drive_filter
                        .as_ref()
                        .is_some_and(|filter| same_path(filter, &drive));
                    if ui
                        .selectable_label(selected, drive.display().to_string())
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetDriveFilter(Some(drive)));
                    }
                }
            });

        let label_width: f32 = ["Month", "-"]
            .into_iter()
            .map(|text| {
                egui::WidgetText::from(text)
                    .into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::FontSelection::Default,
                    )
                    .size()
                    .x
            })
            .sum();
        // The two text edits each have four points of margin on either side.
        let month_group_width =
            label_width + 44.0 + 30.0 + 16.0 + 3.0 * ui.spacing().item_spacing.x;
        let (year_changed, month_changed) = ui
            .allocate_ui_with_layout(
                egui::vec2(month_group_width, ui.spacing().interact_size.y),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label("Month");
                    let year_changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut year)
                                .desired_width(44.0)
                                .hint_text("YYYY"),
                        )
                        .changed();
                    ui.label("-");
                    let month_changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut month)
                                .desired_width(30.0)
                                .hint_text("MM"),
                        )
                        .changed();
                    (year_changed, month_changed)
                },
            )
            .inner;
        if year_changed || month_changed {
            actions.push(ApplicationAction::SetMonthFilter { year, month });
        }

        if ui.button("Clear all filters").clicked() {
            actions.push(ApplicationAction::ClearFilters);
        }
    });
}

fn draw_scan_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal(|ui| {
        let target_label = match &state.scan_target {
            ScanTarget::All => "All available drives".to_owned(),
            ScanTarget::Custom(path) => path.display().to_string(),
        };

        ui.add_sized(
            [150.0, ui.spacing().interact_size.y],
            egui::Label::new(target_label.clone()).truncate(),
        )
        .on_hover_text(target_label.clone());

        theme::primary_scope(ui, |ui| {
            let items =
                scan_menu::scan_menu_items(&state.scan_target, state.scan_controls_disabled());
            ui.add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                ui.spacing_mut().button_padding.x += 6.0;
                ui.menu_button("Scan ▾", |ui| {
                    ui.set_min_width(280.0);
                    for item in &items {
                        if draw_scan_menu_item(ui, item) {
                            actions.push(scan_menu_action(item.action));
                            ui.close_menu();
                        }
                    }
                });
            });
        });
    });
}

fn draw_folder_scope_strip(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal_wrapped(|ui| {
        let folder_label = state
            .parent_filter
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "All folders".to_owned());
        ui.add_sized(
            [150.0, ui.spacing().interact_size.y],
            egui::Label::new(folder_label.clone()).truncate(),
        )
        .on_hover_text(folder_label);

        if ui
            .add_enabled(
                state.selection.is_some() && !state.scan_controls_disabled(),
                egui::Button::new("Use selected folder"),
            )
            .clicked()
        {
            if let Some(parent) = state
                .selection
                .as_ref()
                .map(|entry| entry.parent_folder.clone())
            {
                actions.push(ApplicationAction::SetParentFilter(Some(parent)));
            }
        }
        if state.parent_filter.is_some() {
            if ui
                .add_enabled(
                    !state.scan_controls_disabled(),
                    egui::Button::new("Open folder"),
                )
                .clicked()
            {
                actions.push(ApplicationAction::OpenFilterFolder);
            }
            if ui.button("Clear folder").clicked() {
                actions.push(ApplicationAction::SetParentFilter(None));
            }
        }
    });
}

fn draw_scan_menu_item(ui: &mut egui::Ui, item: &ScanMenuItem) -> bool {
    let text = match &item.hint {
        Some(hint) => format!("{}\n{}", item.title, hint),
        None => item.title.clone(),
    };
    let response = ui.add_enabled(
        item.enabled,
        egui::Button::new(text)
            .min_size(egui::vec2(264.0, 36.0))
            .wrap(),
    );
    if let Some(hint) = &item.hint {
        response.clone().on_hover_text(hint);
    }
    response.clicked()
}

fn scan_menu_action(action: ScanMenuAction) -> ApplicationAction {
    match action {
        ScanMenuAction::RescanCurrentTarget => ApplicationAction::RequestFullRescan,
        ScanMenuAction::ScanAllDrives => ApplicationAction::ChooseAll,
        ScanMenuAction::ChooseFolder => ApplicationAction::RequestCustomPicker,
    }
}

fn draw_worker_controls(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    match &state.active_job {
        Some(ActiveJob::Scan {
            mode,
            kind,
            count,
            current_directory,
            ..
        }) => {
            let scope = match kind {
                ScanKind::Full => "scan target and descendants",
                ScanKind::SelectedFolder => "selected folder and descendants",
            };
            ui.label(format!(
                "Scanning {} mode in {scope}: {count} entries/directories visited.",
                mode_label(*mode)
            ));
            ui.label(format!(
                "Current directory: {}",
                current_directory
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "starting".to_owned())
            ));
        }
        Some(ActiveJob::Repair {
            mode,
            action,
            path,
            cancel_requested,
        }) => {
            ui.label(match action {
                RepairAction::OpenFile => {
                    format!(
                        "Opening {} file and repairing if needed: {}",
                        mode_label(*mode),
                        path.display()
                    )
                }
                RepairAction::OpenWith => {
                    format!(
                        "Choosing an app for {} file: {}",
                        mode_label(*mode),
                        path.display()
                    )
                }
                RepairAction::OpenContainingFolder => {
                    format!(
                        "Opening containing folder for {} file: {}",
                        mode_label(*mode),
                        path.display()
                    )
                }
                RepairAction::OpenFolder => format!("Opening folder: {}", path.display()),
            });
            if ui
                .add_enabled(!*cancel_requested, egui::Button::new("Cancel open/repair"))
                .clicked()
            {
                actions.push(ApplicationAction::RequestCancellation);
            }
        }
        None => {}
    }
}

fn draw_results_toolbar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    draw_split_row(
        ui,
        actions,
        RESULTS_PAGINATION_WIDTH,
        |ui, actions| {
            ui.horizontal_wrapped(|ui| {
                for (view, label) in [
                    (ResultsView::FolderTree, "Folder Tree"),
                    (ResultsView::FlatList, "Flat List"),
                ] {
                    if ui
                        .selectable_label(state.results_view == view, label)
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetResultsView(view));
                    }
                }
            });
        },
        |ui, actions| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(state.page_index > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    actions.push(ApplicationAction::PreviousPage);
                }
                ui.label(page_summary(state));
                if ui
                    .add_enabled(
                        state.page_index < state.last_page_index(),
                        egui::Button::new("Next"),
                    )
                    .clicked()
                {
                    actions.push(ApplicationAction::NextPage);
                }
            });
        },
    );
}

fn draw_results(ui: &mut egui::Ui, state: &ApplicationState, actions: &mut Vec<ApplicationAction>) {
    if state.results.is_empty() {
        ui.label(if state.mode_scanned(state.active_mode) {
            "No indexed results match the current filters."
        } else {
            "This mode has no indexed results yet. Start its scan explicitly when ready."
        });
        return;
    }

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| match state.results_view {
            ResultsView::FolderTree => draw_folder_tree(ui, state, actions),
            ResultsView::FlatList => draw_flat_list(ui, state, actions),
        });
}

fn draw_header_row(ui: &mut egui::Ui, headers: &[&str]) {
    for header in headers {
        ui.strong(*header);
    }
    ui.end_row();
}

fn draw_folder_tree(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let roots = build_folder_tree(&state.folder_summaries, &state.loaded_folder_entries());
    ui.weak("The tree reflects every file matching the current mode and filters.");
    let width = ui.available_width();
    let show_size = width >= 420.0;
    let show_details = width >= 620.0;
    let mut headers = vec!["Name"];
    if show_size {
        headers.push("Size");
    }
    if show_details {
        headers.extend(["Modified", "Type"]);
    }
    egui::Grid::new("shiori_folder_tree")
        .striped(true)
        .spacing([16.0, 6.0])
        .num_columns(4)
        .show(ui, |ui| {
            draw_header_row(ui, &headers);
            for root in &roots {
                draw_tree_node(ui, root, 0, state, actions, show_size, show_details);
            }
        });
}

/// Collapses a chain of folders that contain only one subfolder and no files into one row,
/// returning the combined label and the deepest folder in the chain.
fn compact_folder_chain(node: &FolderTreeNode) -> (String, &FolderTreeNode) {
    let mut label = node.name.to_string_lossy().into_owned();
    let mut current = node;
    while current.files.is_empty() && current.folders.len() == 1 {
        current = &current.folders[0];
        if !label.ends_with(['\\', '/']) {
            label.push(std::path::MAIN_SEPARATOR);
        }
        label.push_str(&current.name.to_string_lossy());
    }
    (label, current)
}

fn draw_tree_node(
    ui: &mut egui::Ui,
    node: &FolderTreeNode,
    depth: usize,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
    show_size: bool,
    show_details: bool,
) {
    let (label, node) = compact_folder_chain(node);
    let expanded = state.folder_is_expanded(&node.path);
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * TREE_INDENT);
        if ui
            .small_button(egui::RichText::new(if expanded { "v" } else { ">" }).monospace())
            .on_hover_text(if expanded { "Collapse" } else { "Expand" })
            .clicked()
        {
            actions.push(ApplicationAction::ToggleTreeFolder(node.path.clone()));
        }
        if ui
            .selectable_label(
                state.parent_filter_is(&node.path),
                egui::RichText::new(label).strong(),
            )
            .on_hover_text("Filter results to this folder and its subfolders.")
            .clicked()
        {
            actions.push(ApplicationAction::SelectTreeFolder(node.path.clone()));
        }
    });
    ui.weak(format!("{} matching file(s)", node.matching_files));
    ui.label("");
    ui.label("Folder");
    ui.end_row();

    if !expanded {
        return;
    }
    for child in &node.folders {
        draw_tree_node(
            ui,
            child,
            depth + 1,
            state,
            actions,
            show_size,
            show_details,
        );
    }
    let file_indent = (depth + 1) as f32 * TREE_INDENT + TREE_INDENT;
    for entry in &node.files {
        draw_file_name_cell(ui, entry, file_indent, state, actions);
        draw_metadata_cells(ui, entry, show_size, show_details);
        ui.end_row();
    }
    if state.folder_has_more_files(&node.path) {
        ui.horizontal(|ui| {
            ui.add_space(file_indent);
            if ui.small_button("Load more files").clicked() {
                actions.push(ApplicationAction::LoadMoreFolderChildren(node.path.clone()));
            }
        });
        ui.end_row();
    }
}

fn draw_flat_list(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let width = ui.available_width();
    let show_size = width >= 420.0;
    let show_details = width >= 620.0;
    let show_folder = width >= 320.0;
    egui::Grid::new("shiori_result_grid")
        .striped(true)
        .spacing([16.0, 6.0])
        .num_columns(5)
        .show(ui, |ui| {
            let mut headers = vec!["Name"];
            if show_size {
                headers.push("Size");
            }
            if show_details {
                headers.extend(["Modified", "Type"]);
            }
            if show_folder {
                headers.push("Folder");
            }
            draw_header_row(ui, &headers);
            for entry in &state.results {
                draw_file_name_cell(ui, entry, 0.0, state, actions);
                draw_metadata_cells(ui, entry, show_size, show_details);
                if show_folder {
                    ui.label(entry.parent_folder.display().to_string());
                }
                ui.end_row();
            }
        });
}

fn draw_file_name_cell(
    ui: &mut egui::Ui,
    entry: &Entry,
    indent: f32,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let response = ui
            .selectable_label(
                state.result_selected(entry),
                entry.file_name.to_string_lossy().into_owned(),
            )
            .on_hover_text(entry.full_path.display().to_string());
        if response.clicked() {
            actions.push(ApplicationAction::SelectResult(entry.full_path.clone()));
        }
        if response.secondary_clicked() && !state.result_selected(entry) {
            actions.push(ApplicationAction::SelectResult(entry.full_path.clone()));
        }
        if response.double_clicked() {
            actions.push(ApplicationAction::SelectResult(entry.full_path.clone()));
            actions.push(ApplicationAction::OpenSelectedFile);
        }
        response.context_menu(|ui| {
            draw_item_actions_menu(ui, entry, state, actions);
        });
    });
}

fn draw_item_actions_menu(
    ui: &mut egui::Ui,
    entry: &Entry,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let can_act = state.result_selected(entry) && !state.scan_controls_disabled();
    let can_rescan = can_act && state.pending_scan_target.is_none();
    let mut choose = |action: ApplicationAction, ui: &mut egui::Ui| {
        actions.push(action);
        ui.close_menu();
    };

    if ui
        .add_enabled(can_act, egui::Button::new("Open"))
        .on_hover_text("Open with the default app; falls back to Open with… if none is set.")
        .clicked()
    {
        choose(ApplicationAction::OpenSelectedFile, ui);
    }
    if ui
        .add_enabled(can_act, egui::Button::new("Open with…"))
        .clicked()
    {
        choose(ApplicationAction::OpenSelectedWith, ui);
    }
    if ui
        .add_enabled(can_act, egui::Button::new("Open containing folder"))
        .clicked()
    {
        choose(ApplicationAction::OpenSelectedFolder, ui);
    }
    if ui
        .add_enabled(can_rescan, egui::Button::new("Rescan selected folder"))
        .clicked()
    {
        choose(ApplicationAction::RequestFolderRescan, ui);
    }
}

fn draw_metadata_cells(ui: &mut egui::Ui, entry: &Entry, show_size: bool, show_details: bool) {
    if show_size {
        ui.label(format_size(entry.size_bytes))
            .on_hover_text(format!("{} bytes", entry.size_bytes));
    }
    if !show_details {
        return;
    }
    match format_modified(entry.modified_timestamp) {
        Ok(modified) => {
            ui.label(modified);
        }
        Err(error) => {
            ui.colored_label(ERROR_COLOR, "Invalid date")
                .on_hover_text(format!(
                    "Unix time {} could not be converted: {error}",
                    entry.modified_timestamp
                ));
        }
    }
    ui.label(if entry.extension.is_empty() {
        category_label(entry.category).to_owned()
    } else {
        format!(
            "{} ({})",
            category_label(entry.category),
            entry.extension.to_ascii_uppercase()
        )
    });
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_worker_messages(context);
        self.drain_picker_messages();
        let mut actions = Vec::new();
        let started = self.startup_error.is_none();

        egui::TopBottomPanel::top("shiori_top_bar").show(context, |ui| {
            ui.add_space(4.0);
            draw_top_bar(ui, &self.state, started, &mut actions);
            ui.add_space(2.0);
        });
        egui::TopBottomPanel::bottom("shiori_status_bar").show(context, |ui| {
            draw_status_bar(
                ui,
                &self.state,
                started,
                started && !self.state.requires_setup(),
            );
        });
        egui::CentralPanel::default().show(context, |ui| {
            ui.add_enabled_ui(
                self.state.pending_scan.is_none() && !self.state.admin_relaunch_pending,
                |ui| {
                    if let Some(message) = &self.startup_error {
                        ui.heading("Initialization failed");
                        ui.colored_label(ERROR_COLOR, message.as_str());
                        return;
                    }
                    if self.state.requires_setup() {
                        draw_setup(ui, &self.state, &mut actions);
                    } else {
                        draw_main(ui, &self.state, &mut actions);
                    }
                },
            );
        });
        draw_scan_confirmation(context, &self.state, &mut actions);
        draw_scan_progress_popup(context, &self.state, &mut actions);
        draw_missing_file_notice(context, &self.state, &mut actions);

        let has_actions = !actions.is_empty();
        for action in actions {
            self.dispatch(action);
        }
        if self.state.close_after_relaunch && !self.close_requested {
            self.close_requested = true;
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.state.custom_picker_pending {
            context.request_repaint_after(Duration::from_millis(50));
        } else if has_actions || self.state.is_busy() {
            context.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use crate::index::{FolderSummary, QueryPage};
    use crate::paths::path_key;
    use crate::repair::{RepairAction, RepairOutcome, RepairRequest};
    use crate::scan_target::ScanTarget;
    use crate::scanner::{Category, Entry, Mode, ScanEvent, ScanRequest, ScanResult, ScanScope};

    use crate::folder_tree::build_folder_tree;

    use super::{
        compact_folder_chain, scan_popup_close_action, ActiveJob, AdminStatus, App,
        ApplicationAction, ApplicationEffect, ApplicationState, ResultsView, ScanKind, PAGE_SIZE,
    };

    fn drives() -> Vec<PathBuf> {
        vec![PathBuf::from(r"C:\"), PathBuf::from(r"D:\")]
    }

    fn summary(path: &str, matching_files: u64) -> FolderSummary {
        let path = PathBuf::from(path);
        FolderSummary {
            path_key: path_key(&path),
            path,
            matching_files,
        }
    }

    fn entry(path: &str, mode: Mode, category: Category) -> Entry {
        let full_path = PathBuf::from(path);
        Entry {
            file_name: full_path.file_name().unwrap().to_os_string(),
            extension: full_path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            parent_folder: full_path.parent().unwrap().to_path_buf(),
            drive: PathBuf::from(r"C:\"),
            size_bytes: 42,
            modified_timestamp: 1_700_000_000,
            category,
            mode,
            full_path,
        }
    }

    fn initialized_state(mode: Mode) -> ApplicationState {
        let mut state = ApplicationState::new(true, drives(), drives(), [true, false]);
        state.admin_status = AdminStatus::Elevated;
        state.reduce(ApplicationAction::SwitchMode(mode));
        state
    }

    fn activate_queued_scan(state: &mut ApplicationState) {
        let Some(ApplicationEffect::StartScan { request, kind }) = state.effects.first().cloned()
        else {
            panic!("the reducer did not queue a scan");
        };
        state.effects.clear();
        state.scan_start_pending = false;
        state.begin_scan(request, kind);
    }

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
}
