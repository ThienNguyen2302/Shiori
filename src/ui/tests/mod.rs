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
    compact_folder_chain, scan_popup_close_action, ActiveJob, AdminStatus, App, ApplicationAction,
    ApplicationEffect, ApplicationState, ResultsView, ScanKind, PAGE_SIZE,
};

mod controls_layout;
mod dialog_layout;
mod header;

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

include!("setup_scan.rs");
include!("query_repair.rs");
include!("targets_actions.rs");
include!("tree_workers.rs");
