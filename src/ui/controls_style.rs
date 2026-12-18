use egui::{Color32, CornerRadius, Frame, Margin, Stroke};

use crate::scan_target::ScanTarget;

pub(super) const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
pub(super) const SLATE_100: Color32 = Color32::from_rgb(241, 245, 249);
pub(super) const SLATE_200: Color32 = Color32::from_rgb(226, 232, 240);
pub(super) const SLATE_500: Color32 = Color32::from_rgb(100, 116, 139);
pub(super) const SKY_50: Color32 = Color32::from_rgb(240, 249, 255);

// Matches the prototype's Tailwind `md` breakpoint, which hides the target chip below it.
pub(super) const TARGET_CHIP_MIN_VIEWPORT: f32 = 768.0;

pub(super) fn target_chip_visible(viewport_width: f32) -> bool {
    viewport_width >= TARGET_CHIP_MIN_VIEWPORT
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
        .inner_margin(Margin::symmetric(8, 4))
}

pub(super) fn target_chip_frame() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, SLATE_200))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 2))
}
