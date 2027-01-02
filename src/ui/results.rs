use super::controls_style;
use super::dialog_layout::{centered_empty_state, path_display_label, path_tooltip};
use super::{
    build_folder_tree, category_label, draw_split_row, format_modified, format_size, page_summary,
    ApplicationAction, ApplicationState, Entry, FolderTreeNode, ResultsView, ERROR_COLOR,
};
#[path = "results_style.rs"]
mod style;
use style::{
    draw_grid_header, draw_styled_cell, results_column_widths, results_columns, results_row_style,
    results_table_width, ResultsColumns, ResultsRowStyle, RESULTS_BORDER, RESULTS_CELL_PADDING,
    RESULTS_COLUMN_GAP, RESULTS_MUTED, RESULTS_SURFACE, RESULTS_TEXT,
};

const RESULTS_TOOLBAR_RIGHT_WIDTH: f32 = 460.0;
const TREE_INDENT_STEP: f32 = super::TREE_INDENT + 4.0;
const TREE_GUIDE_COLOR: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);

fn tree_indent(depth: usize) -> f32 {
    (depth as f32 * TREE_INDENT_STEP).min(126.0)
}

fn draw_tree_guides(ui: &egui::Ui, rect: egui::Rect, depth: usize, marker_left: f32) {
    if depth == 0 {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect);
    let pixels_per_point = ui.ctx().pixels_per_point();
    let align = |value: f32| (value * pixels_per_point).round() / pixels_per_point;
    let stroke = egui::Stroke::new(1.0_f32, TREE_GUIDE_COLOR);

    let top_y = (rect.top() * pixels_per_point).ceil() / pixels_per_point;
    let bottom_y = (rect.bottom() * pixels_per_point).floor() / pixels_per_point;
    let end_x = ((marker_left * pixels_per_point).ceil() - 1.0) / pixels_per_point;
    let mut last_x = None;
    for level in 0..depth {
        let x = align(rect.left() + 8.0 + RESULTS_CELL_PADDING + tree_indent(level));
        if x >= end_x || last_x.is_some_and(|last| x <= last) {
            break;
        }
        painter.line_segment([egui::pos2(x, top_y), egui::pos2(x, bottom_y)], stroke);
        last_x = Some(x);
    }
    if let Some(x) = last_x {
        let y = align(rect.center().y);
        painter.line_segment([egui::pos2(x, y), egui::pos2(end_x, y)], stroke);
    }
}

pub(super) fn draw_results_toolbar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let response = egui::Frame::new()
        .fill(RESULTS_SURFACE)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            draw_split_row(
                ui,
                actions,
                RESULTS_TOOLBAR_RIGHT_WIDTH,
                |ui, actions| {
                    let draw_left_controls = |ui: &mut egui::Ui| {
                        draw_view_switch(ui, state, actions);
                        if state.results_view == ResultsView::FlatList {
                            draw_pagination_controls(ui, state, actions);
                        }
                    };
                    if ui.available_width() < 560.0 {
                        ui.vertical(draw_left_controls);
                    } else {
                        ui.horizontal_wrapped(draw_left_controls);
                    }
                },
                |ui, actions| draw_results_actions(ui, state, actions),
            );
        });
    let rect = response.response.rect;
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(1.0_f32, RESULTS_BORDER),
    );
}

fn draw_pagination_controls(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
            if ui
                .add_enabled(state.page_index > 0, egui::Button::new("Previous"))
                .clicked()
            {
                actions.push(ApplicationAction::PreviousPage);
            }
            ui.label(
                egui::RichText::new(page_summary(state))
                    .size(11.0)
                    .color(RESULTS_TEXT)
                    .monospace(),
            );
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
    });
}

fn draw_view_switch(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(226, 232, 240))
        .stroke(egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgb(203, 213, 225),
        ))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (view, label) in [
                    (ResultsView::FolderTree, "Folder Tree"),
                    (ResultsView::FlatList, "Flat List"),
                ] {
                    let selected = state.results_view == view;
                    let text_color = if selected {
                        RESULTS_TEXT
                    } else {
                        RESULTS_MUTED
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(label).size(12.0).color(text_color),
                            )
                            .selected(selected)
                            .frame(selected)
                            .corner_radius(egui::CornerRadius::same(6)),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetResultsView(view));
                    }
                }
            });
        });
}

fn draw_results_actions(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let folder_selected =
        state.results_view == ResultsView::FolderTree && state.parent_filter.is_some();
    let item_selected = folder_selected || state.selection.is_some();
    let can_act = item_selected && !state.scan_controls_disabled();
    let can_rescan = can_act && state.pending_scan_target.is_none();
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
        ui.horizontal_wrapped(|ui| {
            if folder_selected {
                controls_style::primary_button_frame().show(ui, |ui| {
                    if ui
                        .add_enabled(
                            can_act,
                            egui::Button::new("Open selected folder").frame(false),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::OpenFilterFolder);
                    }
                });
                controls_style::secondary_button_frame().show(ui, |ui| {
                    if ui
                        .add_enabled(
                            can_rescan,
                            egui::Button::new("Rescan selected folder").frame(false),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::RequestFolderRescan);
                    }
                });
            } else {
                controls_style::primary_button_frame().show(ui, |ui| {
                    if ui
                        .add_enabled(can_act, egui::Button::new("Open").frame(false))
                        .clicked()
                    {
                        actions.push(ApplicationAction::OpenSelectedFile);
                    }
                });
                controls_style::secondary_button_frame().show(ui, |ui| {
                    if ui
                        .add_enabled(
                            can_act,
                            egui::Button::new("Open containing folder").frame(false),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::OpenSelectedFolder);
                    }
                });
                controls_style::secondary_button_frame().show(ui, |ui| {
                    if ui
                        .add_enabled(
                            can_rescan,
                            egui::Button::new("Rescan selected folder").frame(false),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::RequestFolderRescan);
                    }
                });
            }
            if !item_selected {
                ui.label(
                    egui::RichText::new("Select a file or folder to enable actions.")
                        .size(11.0)
                        .color(RESULTS_MUTED),
                );
            }
        });
    });
}

pub(super) fn draw_results(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    if state.results.is_empty() {
        let scanning_current_mode = matches!(
            &state.active_job,
            Some(super::ActiveJob::Scan { mode, .. }) if *mode == state.active_mode
        );
        let (title, hint) = if scanning_current_mode {
            ("Scanning… Results update after a successful scan.", "")
        } else if state.mode_scanned(state.active_mode) {
            (
                "No indexed results match the current filters.",
                "Try changing or clearing the filters.",
            )
        } else {
            (
                "This mode has no indexed results yet. Start its scan explicitly when ready.",
                "Choose a scan target when you are ready.",
            )
        };
        centered_empty_state(ui, title, hint);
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

fn results_headers(view: ResultsView, columns: ResultsColumns) -> Vec<&'static str> {
    let mut headers = vec!["Name"];
    if view == ResultsView::FlatList && columns.show_folder {
        headers.push("Folder");
    }
    if columns.show_size {
        headers.push("Size");
    }
    if columns.show_modified {
        headers.push("Modified");
    }
    if columns.show_type {
        headers.push("Type");
    }
    headers
}

fn draw_folder_tree(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let roots = build_folder_tree(&state.folder_summaries, &state.loaded_folder_entries());
    ui.add(
        egui::Label::new(
            egui::RichText::new(
                "The tree reflects every file matching the current mode and filters.",
            )
            .size(11.0)
            .color(RESULTS_MUTED),
        )
        .truncate(),
    );
    let columns = results_columns(ResultsView::FolderTree, ui.ctx().screen_rect().width());
    let widths = results_column_widths(ui.available_width(), ResultsView::FolderTree, columns);
    let headers = results_headers(ResultsView::FolderTree, columns);
    let mut row_index = 0;
    let table_width = results_table_width(&widths);
    let mut tree_context = TreeRenderContext {
        state,
        actions,
        columns,
        widths: &widths,
        table_width,
    };
    egui::Grid::new("shiori_folder_tree")
        .spacing([RESULTS_COLUMN_GAP, 0.0])
        .num_columns(widths.len())
        .show(ui, |ui| {
            draw_grid_header(ui, &headers, tree_context.widths);
            for root in &roots {
                draw_tree_node(ui, root, 0, &mut tree_context, &mut row_index);
            }
        });
}

/// Collapses a chain of folders that contain only one subfolder and no files into one row,
/// returning the combined label and the deepest folder in the chain.
#[cfg(test)]
pub(super) fn compact_folder_chain(node: &FolderTreeNode) -> (String, &FolderTreeNode) {
    let mut label = node.name.to_string_lossy().into_owned();
    let mut current = node;
    while current.files.is_empty() && current.folders.len() == 1 {
        current = &current.folders[0];
        if !label.ends_with(['\\', '/']) {
            label.push_str(" > ");
        }
        label.push_str(&current.name.to_string_lossy());
    }
    (label, current)
}

fn folder_breadcrumb_job(ui: &egui::Ui, label: &str) -> egui::text::LayoutJob {
    let font_id = ui.style().text_styles[&egui::TextStyle::Button].clone();
    let mut job = egui::text::LayoutJob {
        halign: egui::Align::Min,
        ..Default::default()
    };
    for (index, segment) in label.split(" > ").enumerate() {
        if index > 0 {
            job.append(
                " > ",
                0.0,
                egui::text::TextFormat {
                    font_id: font_id.clone(),
                    color: RESULTS_MUTED,
                    ..Default::default()
                },
            );
        }
        job.append(
            segment,
            0.0,
            egui::text::TextFormat {
                font_id: font_id.clone(),
                color: ui.visuals().strong_text_color(),
                ..Default::default()
            },
        );
    }
    job
}

fn folder_path_breadcrumb(path: &std::path::Path) -> String {
    path.components()
        .filter_map(|component| match component {
            std::path::Component::Prefix(prefix) => Some(
                prefix
                    .as_os_str()
                    .to_string_lossy()
                    .trim_end_matches('\\')
                    .to_owned(),
            ),
            std::path::Component::RootDir => None,
            std::path::Component::CurDir => None,
            std::path::Component::ParentDir => Some("..".to_owned()),
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
        })
        .collect::<Vec<_>>()
        .join(" > ")
}

struct TreeRenderContext<'a> {
    state: &'a ApplicationState,
    actions: &'a mut Vec<ApplicationAction>,
    columns: ResultsColumns,
    widths: &'a [f32],
    table_width: f32,
}

fn draw_tree_node(
    ui: &mut egui::Ui,
    node: &FolderTreeNode,
    depth: usize,
    context: &mut TreeRenderContext<'_>,
    row_index: &mut usize,
) {
    let label = node.name.to_string_lossy().into_owned();
    let expanded = context.state.folder_is_expanded(&node.path);
    let style = results_row_style(
        ui,
        context.table_width,
        *row_index,
        context.state.parent_filter_is(&node.path),
    );
    let mut column_index = 0;
    draw_styled_cell(ui, context.widths[column_index], style, |cell_ui, rect| {
        cell_ui.add_space(tree_indent(depth));
        let caret_response = cell_ui
            .add_sized(
                [18.0, 20.0],
                egui::Button::new(
                    egui::RichText::new(if expanded { "v" } else { ">" }).monospace(),
                )
                .frame(false),
            )
            .on_hover_text(if expanded { "Collapse" } else { "Expand" });
        if caret_response.clicked() {
            context
                .actions
                .push(ApplicationAction::ToggleTreeFolder(node.path.clone()));
        }
        draw_tree_guides(cell_ui, rect, depth, caret_response.rect.left());
        cell_ui.add_space(4.0);
        let count = format!("{} matching file(s)", node.matching_files);
        let count_font = egui::FontId::proportional(10.0);
        let count_text_width = cell_ui
            .painter()
            .layout_no_wrap(count.clone(), count_font.clone(), RESULTS_MUTED)
            .size()
            .x;
        let available_width = cell_ui.available_width();
        let count_width = (count.len() as f32 * 5.5)
            .clamp(72.0, 132.0)
            .min(available_width * 0.45);
        let name_width = (available_width - count_width - 8.0).max(0.0);
        let breadcrumb = folder_breadcrumb_job(cell_ui, &label);
        let response = cell_ui
            .allocate_ui_with_layout(
                egui::vec2(name_width, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |name_ui| {
                    name_ui.set_min_width(name_width);
                    name_ui.add(
                        egui::Button::new(breadcrumb)
                            .selected(style.selected)
                            .truncate()
                            .frame(false),
                    )
                },
            )
            .inner;
        let response = path_tooltip(response, &folder_path_breadcrumb(&node.path));
        if response.clicked() {
            context
                .actions
                .push(ApplicationAction::SelectTreeFolder(node.path.clone()));
        }
        cell_ui.allocate_ui_with_layout(
            egui::vec2(count_width, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |count_ui| {
                count_ui.set_min_width(count_width);
                count_ui.add_space((count_width - count_text_width).max(0.0));
                count_ui.add(
                    egui::Label::new(
                        egui::RichText::new(count)
                            .font(count_font)
                            .color(RESULTS_MUTED),
                    )
                    .truncate(),
                );
            },
        );
    });
    column_index += 1;

    if context.columns.show_size {
        draw_styled_cell(ui, context.widths[column_index], style, |_, _| {});
        column_index += 1;
    }
    if context.columns.show_modified {
        draw_styled_cell(ui, context.widths[column_index], style, |_, _| {});
        column_index += 1;
    }
    if context.columns.show_type {
        draw_styled_cell(ui, context.widths[column_index], style, |cell_ui, _| {
            cell_ui.label(egui::RichText::new("Folder").color(RESULTS_MUTED));
        });
    }
    ui.end_row();
    *row_index += 1;

    if !expanded {
        return;
    }
    for child in &node.folders {
        draw_tree_node(ui, child, depth + 1, context, row_index);
    }
    for entry in &node.files {
        let style = results_row_style(
            ui,
            context.table_width,
            *row_index,
            context.state.result_selected(entry),
        );
        draw_file_name_cell(
            ui,
            entry,
            context.widths[0],
            depth + 1,
            style,
            context.state,
            context.actions,
        );
        let mut column_index = 1;
        draw_metadata_cells(
            ui,
            entry,
            context.columns,
            context.widths,
            &mut column_index,
            style,
        );
        ui.end_row();
        *row_index += 1;
    }
    if context.state.folder_has_more_files(&node.path) {
        let style = results_row_style(ui, context.table_width, *row_index, false);
        draw_styled_cell(ui, context.widths[0], style, |cell_ui, _| {
            cell_ui.add_space(tree_indent(depth + 1));
            if cell_ui.small_button("Load more files").clicked() {
                context
                    .actions
                    .push(ApplicationAction::LoadMoreFolderChildren(node.path.clone()));
            }
        });
        ui.end_row();
        *row_index += 1;
    }
}

fn draw_flat_list(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let columns = results_columns(ResultsView::FlatList, ui.ctx().screen_rect().width());
    let widths = results_column_widths(ui.available_width(), ResultsView::FlatList, columns);
    let headers = results_headers(ResultsView::FlatList, columns);
    let mut row_index = 0;
    let table_width = results_table_width(&widths);
    egui::Grid::new("shiori_result_grid")
        .spacing([RESULTS_COLUMN_GAP, 0.0])
        .num_columns(widths.len())
        .show(ui, |ui| {
            draw_grid_header(ui, &headers, &widths);
            for entry in &state.results {
                let style =
                    results_row_style(ui, table_width, row_index, state.result_selected(entry));
                draw_file_name_cell(ui, entry, widths[0], 0, style, state, actions);
                let mut column_index = 1;
                if columns.show_folder {
                    let folder_width = widths[column_index];
                    draw_styled_cell(ui, folder_width, style, |cell_ui, _| {
                        let folder = entry.parent_folder.display().to_string();
                        let response = cell_ui.add(path_display_label(
                            egui::Label::new(egui::RichText::new(folder.clone()).monospace())
                                .truncate(),
                        ));
                        path_tooltip(response, &folder);
                    });
                    column_index += 1;
                }
                draw_metadata_cells(ui, entry, columns, &widths, &mut column_index, style);
                ui.end_row();
                row_index += 1;
            }
        });
}

fn draw_file_name_cell(
    ui: &mut egui::Ui,
    entry: &Entry,
    width: f32,
    depth: usize,
    style: ResultsRowStyle,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    draw_styled_cell(ui, width, style, |cell_ui, rect| {
        cell_ui.add_space(tree_indent(depth));
        let (marker, _) = cell_ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
        cell_ui
            .painter()
            .circle_filled(marker.center(), 3.0, egui::Color32::from_rgb(2, 132, 199));
        draw_tree_guides(cell_ui, rect, depth, marker.left());
        cell_ui.add_space(6.0);
        let name_width = cell_ui.available_width();
        let button = egui::Button::new(entry.file_name.to_string_lossy().into_owned())
            .selected(state.result_selected(entry))
            .truncate()
            .frame(false);
        let response = if depth > 0 {
            cell_ui
                .allocate_ui_with_layout(
                    egui::vec2(name_width, 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |name_ui| name_ui.add(button),
                )
                .inner
        } else {
            cell_ui.add_sized([name_width, 22.0], button)
        };
        let path = entry.full_path.display().to_string();
        let response = path_tooltip(response, &path);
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

fn draw_metadata_cells(
    ui: &mut egui::Ui,
    entry: &Entry,
    columns: ResultsColumns,
    widths: &[f32],
    column_index: &mut usize,
    style: ResultsRowStyle,
) {
    if columns.show_size {
        let size = format_size(entry.size_bytes);
        draw_styled_cell(ui, widths[*column_index], style, |cell_ui, _| {
            cell_ui
                .add(egui::Label::new(egui::RichText::new(size).monospace()).truncate())
                .on_hover_text(format!("{} bytes", entry.size_bytes));
        });
        *column_index += 1;
    }
    if columns.show_modified {
        draw_styled_cell(
            ui,
            widths[*column_index],
            style,
            |cell_ui, _| match format_modified(entry.modified_timestamp) {
                Ok(modified) => {
                    cell_ui.add(egui::Label::new(modified).truncate());
                }
                Err(error) => {
                    cell_ui
                        .colored_label(ERROR_COLOR, "Invalid date")
                        .on_hover_text(format!(
                            "Unix time {} could not be converted: {error}",
                            entry.modified_timestamp
                        ));
                }
            },
        );
        *column_index += 1;
    }
    if columns.show_type {
        let file_type = if entry.extension.is_empty() {
            category_label(entry.category).to_owned()
        } else {
            format!(
                "{} ({})",
                category_label(entry.category),
                entry.extension.to_ascii_uppercase()
            )
        };
        draw_styled_cell(ui, widths[*column_index], style, |cell_ui, _| {
            let response = cell_ui.add(egui::Label::new(file_type).truncate());
            let path = entry.full_path.display().to_string();
            path_tooltip(response, &path);
        });
        *column_index += 1;
    }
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

#[cfg(test)]
#[path = "tests/results_layout.rs"]
mod results_layout_tests;
