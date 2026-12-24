use super::ResultsView;

pub(super) const RESULTS_WHITE: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
pub(super) const RESULTS_SURFACE: egui::Color32 = egui::Color32::from_rgb(248, 250, 252);
pub(super) const RESULTS_STRIPE: egui::Color32 = egui::Color32::from_rgb(248, 250, 252);
pub(super) const RESULTS_HOVER: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
pub(super) const RESULTS_SELECTED: egui::Color32 = egui::Color32::from_rgb(224, 242, 254);
pub(super) const RESULTS_BORDER: egui::Color32 = egui::Color32::from_rgb(226, 232, 240);
pub(super) const RESULTS_DIVIDER: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
pub(super) const RESULTS_MUTED: egui::Color32 = egui::Color32::from_rgb(100, 116, 139);
pub(super) const RESULTS_TEXT: egui::Color32 = egui::Color32::from_rgb(30, 41, 59);
pub(super) const RESULTS_ROW_HEIGHT: f32 = 30.0;
pub(super) const RESULTS_HEADER_HEIGHT: f32 = 28.0;
pub(super) const RESULTS_COLUMN_GAP: f32 = 12.0;
pub(super) const RESULTS_CELL_PADDING: f32 = 8.0;
const RESULTS_SIZE_WIDTH: f32 = 96.0;
const RESULTS_MODIFIED_WIDTH: f32 = 136.0;
const RESULTS_TYPE_WIDTH: f32 = 120.0;
const RESULTS_FOLDER_WIDTH: f32 = 240.0;

#[derive(Clone, Copy)]
pub(super) struct ResultsColumns {
    pub(super) show_size: bool,
    pub(super) show_modified: bool,
    pub(super) show_type: bool,
    pub(super) show_folder: bool,
}

#[derive(Clone, Copy)]
pub(super) struct ResultsRowStyle {
    pub(super) selected: bool,
    striped: bool,
    hovered: bool,
}

pub(super) fn results_columns(view: ResultsView, viewport_width: f32) -> ResultsColumns {
    ResultsColumns {
        show_size: viewport_width >= 820.0,
        show_modified: viewport_width >= 960.0,
        show_type: viewport_width >= 740.0,
        show_folder: view == ResultsView::FlatList && viewport_width >= 780.0,
    }
}

pub(super) fn results_column_widths(
    available_width: f32,
    view: ResultsView,
    columns: ResultsColumns,
) -> Vec<f32> {
    let mut fixed_widths = Vec::new();
    if view == ResultsView::FlatList && columns.show_folder {
        fixed_widths.push(RESULTS_FOLDER_WIDTH);
    }
    if columns.show_size {
        fixed_widths.push(RESULTS_SIZE_WIDTH);
    }
    if columns.show_modified {
        fixed_widths.push(RESULTS_MODIFIED_WIDTH);
    }
    if columns.show_type {
        fixed_widths.push(RESULTS_TYPE_WIDTH);
    }

    let column_count = fixed_widths.len() + 1;
    let gaps = RESULTS_COLUMN_GAP * column_count.saturating_sub(1) as f32;
    let name_width = (available_width - fixed_widths.iter().sum::<f32>() - gaps).max(180.0);
    let mut widths = Vec::with_capacity(column_count);
    widths.push(name_width);
    widths.extend(fixed_widths);
    widths
}

pub(super) fn results_table_width(widths: &[f32]) -> f32 {
    widths.iter().sum::<f32>() + RESULTS_COLUMN_GAP * widths.len().saturating_sub(1) as f32
}

pub(super) fn draw_grid_header(ui: &mut egui::Ui, headers: &[&str], widths: &[f32]) {
    for (header, width) in headers.iter().zip(widths) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(*width, RESULTS_HEADER_HEIGHT),
            egui::Sense::hover(),
        );
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::ZERO, RESULTS_SURFACE);
        ui.painter().line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            egui::Stroke::new(1.0, RESULTS_BORDER),
        );
        let inner = rect.shrink2(egui::vec2(RESULTS_CELL_PADDING, 3.0));
        let mut cell_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        cell_ui.add(
            egui::Label::new(
                egui::RichText::new(*header)
                    .size(11.0)
                    .strong()
                    .color(RESULTS_MUTED),
            )
            .truncate(),
        );
    }
    ui.end_row();
}

pub(super) fn draw_tree_guides(painter: &egui::Painter, rect: egui::Rect, depth: usize) {
    let stroke = egui::Stroke::new(1.0, RESULTS_BORDER);
    for level in 0..depth {
        let x = rect.left() + RESULTS_CELL_PADDING + 8.0 + level as f32 * super::TREE_INDENT;
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            stroke,
        );
    }
    if depth > 0 {
        let x = rect.left() + RESULTS_CELL_PADDING + 8.0 + (depth - 1) as f32 * super::TREE_INDENT;
        painter.line_segment(
            [
                egui::pos2(x, rect.center().y),
                egui::pos2(x + 8.0, rect.center().y),
            ],
            stroke,
        );
    }
}

pub(super) fn results_row_style(
    ui: &egui::Ui,
    table_width: f32,
    row_index: usize,
    selected: bool,
) -> ResultsRowStyle {
    let rect =
        egui::Rect::from_min_size(ui.cursor().min, egui::vec2(table_width, RESULTS_ROW_HEIGHT));
    ResultsRowStyle {
        selected,
        striped: row_index % 2 == 1,
        hovered: ui.rect_contains_pointer(rect),
    }
}

pub(super) fn draw_styled_cell(
    ui: &mut egui::Ui,
    width: f32,
    style: ResultsRowStyle,
    add_contents: impl FnOnce(&mut egui::Ui, egui::Rect),
) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(width, RESULTS_ROW_HEIGHT), egui::Sense::hover());
    let fill = if style.selected {
        RESULTS_SELECTED
    } else if style.hovered {
        RESULTS_HOVER
    } else if style.striped {
        RESULTS_STRIPE
    } else {
        RESULTS_WHITE
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::ZERO, fill);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(1.0, RESULTS_DIVIDER),
    );
    let content_rect = rect.shrink2(egui::vec2(RESULTS_CELL_PADDING, 3.0));
    let mut cell_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    add_contents(&mut cell_ui, rect);
}
