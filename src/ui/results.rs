use super::{
    build_folder_tree, category_label, draw_split_row, format_modified, format_size, page_summary,
    ApplicationAction, ApplicationState, Entry, FolderTreeNode, ResultsView, ERROR_COLOR,
    RESULTS_PAGINATION_WIDTH, TREE_INDENT,
};

pub(super) fn draw_results_toolbar(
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

pub(super) fn draw_results(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    if state.results.is_empty() {
        ui.label(if state.mode_scanned(state.active_mode) {
            "No indexed results match the current filters."
        } else {
            "This mode has no indexed results yet. Start its scan explicitly when ready."
        });
        return;
    }

    egui::ScrollArea::both()
        .id_salt("scanned_results")
        .max_height(ui.available_height())
        .min_scrolled_height(0.0)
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
pub(super) fn compact_folder_chain(node: &FolderTreeNode) -> (String, &FolderTreeNode) {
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
