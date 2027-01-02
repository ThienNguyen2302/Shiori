use egui::{Color32, CornerRadius, Frame, Margin, Stroke};

use crate::scan_target::ScanTarget;

pub(super) const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
pub(super) const SLATE_100: Color32 = Color32::from_rgb(241, 245, 249);
pub(super) const SLATE_200: Color32 = Color32::from_rgb(226, 232, 240);
pub(super) const SLATE_300: Color32 = Color32::from_rgb(203, 213, 225);
pub(super) const SLATE_500: Color32 = Color32::from_rgb(100, 116, 139);
pub(super) const SKY_50: Color32 = Color32::from_rgb(240, 249, 255);

pub(super) const SEARCH_PADDING_X: i8 = 8;
pub(super) const YEAR_INPUT_WIDTH: f32 = 46.0;
pub(super) const MONTH_INPUT_WIDTH: f32 = 30.0;

// Gap between filter groups and wrapped rows.
pub(super) const GROUP_GAP: f32 = 8.0;
// Gap between the parts inside one group, such as a label and its control.
pub(super) const FIELD_GAP: f32 = 6.0;
// Gap between the scan-scope tier and the filter tier.
pub(super) const SECTION_GAP: f32 = 8.0;

// Shared frame for every text input in Part 2: search, year, and month.
pub(super) fn input_frame() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, SLATE_300))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(SEARCH_PADDING_X, 2))
}

pub(super) fn target_chip_text(target: &ScanTarget) -> String {
    match target {
        ScanTarget::All => "All available drives".to_owned(),
        ScanTarget::Custom(path) => path.display().to_string(),
    }
}

pub(super) fn scan_group_frame() -> Frame {
    Frame::new()
        .fill(SLATE_100)
        .stroke(Stroke::new(1.0_f32, SLATE_200))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 0))
}

pub(super) fn target_chip_frame() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, SLATE_200))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 2))
}

pub(super) fn folder_filter_frame() -> Frame {
    Frame::new()
        .fill(SKY_50)
        .stroke(Stroke::new(1.0_f32, SLATE_300))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 4))
}

pub(super) fn primary_button_frame() -> Frame {
    Frame::new()
        .fill(SLATE_100)
        .stroke(Stroke::new(1.0_f32, SLATE_200))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 2))
}

pub(super) fn secondary_button_frame() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, SLATE_300))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 2))
}
