use super::{
    contains_path, drive_root, mode_index, path_key, same_path, scan_request, ActiveJob,
    AdminStatus, ApplicationEffect, ApplicationState, Entry, FolderSummary, HashMap, HashSet, Mode,
    Path, PathBuf, QueryFilter, QueryPage, ResultsView, ScanTarget, PAGE_SIZE,
};

impl ApplicationState {
    pub(super) fn new(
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

    pub(super) fn folder_is_expanded(&self, path: &Path) -> bool {
        self.expanded_folders.contains(&path_key(path))
    }

    pub(super) fn toggle_folder_expanded(&mut self, path: &Path) {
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

    pub(super) fn expand_ancestors_for_paths(&mut self, paths: &[PathBuf]) {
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

    pub(super) fn load_folder_summaries(&mut self, summaries: Vec<FolderSummary>) {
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
    pub(super) fn folder_child_loads(&mut self) -> Vec<(PathBuf, u64)> {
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

    pub(super) fn store_folder_child_page(&mut self, folder: &Path, offset: u64, page: QueryPage) {
        let cached = self.folder_child_pages.entry(path_key(folder)).or_default();
        if offset == 0 {
            cached.entries = page.entries;
        } else {
            cached.entries.extend(page.entries);
        }
        cached.total = page.total;
    }

    pub(super) fn loaded_folder_entries(&self) -> Vec<Entry> {
        self.folder_child_pages
            .values()
            .flat_map(|page| page.entries.iter().cloned())
            .collect()
    }

    pub(super) fn folder_has_more_files(&self, folder: &Path) -> bool {
        self.folder_child_pages
            .get(&path_key(folder))
            .is_some_and(|page| (page.entries.len() as u64) < page.total)
    }

    pub(super) fn parent_filter_is(&self, path: &Path) -> bool {
        self.parent_filter
            .as_deref()
            .is_some_and(|active| same_path(active, path))
    }

    pub(super) fn requires_setup(&self) -> bool {
        !self.consent_given
    }

    pub(super) fn is_busy(&self) -> bool {
        self.active_job.is_some()
    }

    pub(super) fn scan_controls_disabled(&self) -> bool {
        self.is_busy()
            || self.setup_pending
            || self.custom_picker_pending
            || self.pending_scan_target.is_some()
            || self.pending_scan.is_some()
            || self.scan_start_pending
            || self.admin_relaunch_pending
            || self.close_after_relaunch
    }

    pub(super) fn scan_cancel_controls_enabled(&self) -> bool {
        matches!(
            &self.active_job,
            Some(ActiveJob::Scan {
                cancel_requested: false,
                ..
            })
        )
    }

    pub(super) fn mode_scanned(&self, mode: Mode) -> bool {
        self.mode_scan_state[mode_index(mode)]
    }

    pub(super) fn draft_drive_selected(&self, drive: &Path) -> bool {
        contains_path(&self.draft_selected_drives, drive)
    }

    pub(super) fn result_selected(&self, entry: &Entry) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|selection| same_path(&selection.full_path, &entry.full_path))
    }

    pub(super) fn filter_drives(&self) -> Vec<PathBuf> {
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

    pub(super) fn query_filter(&self) -> QueryFilter {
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
    pub(super) fn tree_filter(&self) -> QueryFilter {
        let mut filter = self.query_filter();
        filter.offset = 0;
        filter
    }

    pub(super) fn parsed_month_filter(&self) -> Option<(i32, u32)> {
        if self.month_year.is_empty() && self.month_number.is_empty() {
            return None;
        }
        let year = self.month_year.parse::<i32>().ok()?;
        let month = self.month_number.parse::<u32>().ok()?;
        ((1..=9999).contains(&year) && (1..=12).contains(&month)).then_some((year, month))
    }

    pub(super) fn request_scan_target_persistence(&mut self, target: ScanTarget) {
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

    pub(super) fn apply_scan_target(&mut self, target: ScanTarget) {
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

    pub(super) fn align_scan_filters(&mut self, target: &ScanTarget) {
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

    pub(super) fn invalidate_query(&mut self) {
        self.page_index = 0;
        self.selection = None;
        self.query_dirty = true;
        self.tree_dirty = true;
        self.expand_on_refresh = true;
    }

    pub(super) fn last_page_index(&self) -> u64 {
        if self.total_results == 0 {
            0
        } else {
            (self.total_results - 1) / u64::from(PAGE_SIZE)
        }
    }

    pub(super) fn set_status(&mut self, message: impl Into<String>) {
        self.status_message = message.into();
        self.status_is_error = false;
    }

    pub(super) fn set_status_error(&mut self, message: impl Into<String>) {
        self.status_message = message.into();
        self.status_is_error = true;
    }
}
