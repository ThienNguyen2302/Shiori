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

mod app;
mod controls;
mod controls_style;
mod dialogs;
mod icons;
mod reducer;
mod results;
mod state;
mod workflows;

use controls::{draw_main, draw_split_row};
#[cfg(test)]
use dialogs::scan_popup_close_action;
use dialogs::{
    draw_missing_file_notice, draw_scan_confirmation, draw_scan_progress_popup, draw_setup,
    draw_status_bar, draw_top_bar, draw_warnings, page_summary,
};
#[cfg(test)]
use results::compact_folder_chain;
use results::{draw_results, draw_results_toolbar};

const PAGE_SIZE: u32 = 100;
const MAX_MESSAGES_PER_FRAME: usize = 256;
const MAX_VISIBLE_WARNINGS: usize = 24;
const TREE_INDENT: f32 = 16.0;
const ERROR_COLOR: egui::Color32 = theme::ERROR;
const SPLIT_ROW_MIN_WIDTH: f32 = 760.0;
// Used until the scan group has been measured in a previous frame.
const SCAN_GROUP_DEFAULT_WIDTH: f32 = 120.0;
const RESULTS_PAGINATION_WIDTH: f32 = 300.0;
const SEARCH_MIN_WIDTH: f32 = 165.0;
const SEARCH_MAX_WIDTH: f32 = 235.0;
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

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_worker_messages(context);
        self.drain_picker_messages();
        let mut actions = Vec::new();
        let started = self.startup_error.is_none();

        egui::TopBottomPanel::top("shiori_top_bar")
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(context, |ui| {
                draw_top_bar(ui, &self.state, started, &mut actions);
                let rect = ui.min_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left() - 16.0, rect.bottom() + 9.0),
                        egui::pos2(rect.right() + 16.0, rect.bottom() + 9.0),
                    ],
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(226, 232, 240)),
                );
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
mod tests;
