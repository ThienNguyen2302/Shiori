use egui::{Color32, Painter, Rect, Shape, Stroke};

pub(super) fn paint_magnifier(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let stroke = Stroke::new(size * 0.12, color);
    let center = rect.center() + egui::vec2(-size * 0.08, -size * 0.08);
    let radius = size * 0.32;
    painter.circle_stroke(center, radius, stroke);
    let handle_start = center + egui::vec2(radius * 0.72, radius * 0.72);
    let handle_end = center + egui::vec2(size * 0.42, size * 0.42);
    painter.line_segment([handle_start, handle_end], stroke);
}

pub(super) fn paint_play(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let center = rect.center();
    let points = vec![
        center + egui::vec2(-size * 0.3, -size * 0.4),
        center + egui::vec2(size * 0.4, 0.0),
        center + egui::vec2(-size * 0.3, size * 0.4),
    ];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

pub(super) fn paint_chevron_down(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let stroke = Stroke::new(size * 0.14, color);
    let center = rect.center();
    let left = center + egui::vec2(-size * 0.35, -size * 0.12);
    let tip = center + egui::vec2(0.0, size * 0.2);
    let right = center + egui::vec2(size * 0.35, -size * 0.12);
    painter.line_segment([left, tip], stroke);
    painter.line_segment([tip, right], stroke);
}
