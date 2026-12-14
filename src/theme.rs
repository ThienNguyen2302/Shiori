use egui::{Color32, CornerRadius, Margin, Stroke};

const PANEL: Color32 = Color32::from_rgb(238, 241, 245);
const SURFACE: Color32 = Color32::from_rgb(248, 250, 252);
const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
const BORDER: Color32 = Color32::from_rgb(226, 232, 240);
const TEXT: Color32 = Color32::from_rgb(15, 23, 42);
const HOVER_FILL: Color32 = Color32::from_rgb(241, 245, 249);
const SELECTION: Color32 = Color32::from_rgb(224, 242, 254);
pub const ACCENT: Color32 = Color32::from_rgb(2, 132, 199);
const ACCENT_HOVER: Color32 = Color32::from_rgb(3, 105, 161);
pub const ERROR: Color32 = Color32::from_rgb(185, 28, 28);

const CONTROL_ROUNDING: CornerRadius = CornerRadius::same(8);
const PANEL_ROUNDING: CornerRadius = CornerRadius::same(12);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = PANEL;
    visuals.window_fill = WHITE;
    visuals.extreme_bg_color = WHITE;
    visuals.faint_bg_color = SURFACE;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = PANEL_ROUNDING;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = SELECTION;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    let widgets = &mut visuals.widgets;
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = CONTROL_ROUNDING;
        widget.bg_stroke = Stroke::new(1.0_f32, BORDER);
    }
    widgets.hovered.weak_bg_fill = HOVER_FILL;
    widgets.hovered.bg_fill = HOVER_FILL;
    widgets.inactive.weak_bg_fill = SURFACE;
    widgets.inactive.bg_fill = WHITE;
    widgets.inactive.fg_stroke.color = TEXT;

    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
    });
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(PANEL_ROUNDING)
        .inner_margin(Margin::same(12))
}

pub fn primary_scope<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            widget.weak_bg_fill = ACCENT;
            widget.bg_fill = ACCENT;
            widget.fg_stroke.color = WHITE;
            widget.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        }
        widgets.hovered.weak_bg_fill = ACCENT_HOVER;
        widgets.hovered.bg_fill = ACCENT_HOVER;
        add_contents(ui)
    })
    .inner
}
