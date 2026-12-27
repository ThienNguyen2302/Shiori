pub(super) fn dialog_max_width(viewport_width: f32) -> f32 {
    (viewport_width - 32.0).clamp(0.0, 480.0)
}

fn wrapped_job_with_style(style: &egui::Style, text: &str, width: f32) -> egui::text::LayoutJob {
    let font_id = style
        .text_styles
        .get(&egui::TextStyle::Body)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(14.0));
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat::simple(font_id, style.visuals.text_color()),
    );
    job.wrap.max_width = width.max(1.0);
    job.wrap.break_anywhere = true;
    job
}

fn wrapped_job(ui: &egui::Ui, text: &str, width: f32) -> egui::text::LayoutJob {
    wrapped_job_with_style(ui.style(), text, width)
}

pub(super) fn path_display_label(label: egui::Label) -> impl egui::Widget {
    move |ui: &mut egui::Ui| {
        let (pos, galley, response) = label.layout_in_ui(ui);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), galley.text())
        });
        if ui.is_rect_visible(response.rect) {
            let color = ui.visuals().text_color();
            let underline = if response.has_focus() || response.highlighted() {
                egui::Stroke::new(1.0_f32, color)
            } else {
                egui::Stroke::NONE
            };
            if ui.style().interaction.selectable_labels {
                egui::text_selection::LabelSelectionState::label_text_selection(
                    ui, &response, pos, galley, color, underline,
                );
            } else {
                ui.painter().add(
                    egui::epaint::TextShape::new(pos, galley, color).with_underline(underline),
                );
            }
        }
        response
    }
}

fn path_preview(ui: &egui::Ui, text: &str, width: f32) -> egui::text::LayoutJob {
    let full = wrapped_job(ui, text, width);
    let full_galley = ui.fonts(|fonts| fonts.layout_job(full.clone()));
    if full_galley.rows.len() <= 2 {
        return full;
    }

    let chars: Vec<char> = text.chars().collect();
    let candidate = |retained: usize| {
        let prefix = retained.div_ceil(2);
        let suffix = retained - prefix;
        let mut preview: String = chars.iter().take(prefix).collect();
        preview.push('…');
        preview.extend(chars.iter().skip(chars.len() - suffix));
        wrapped_job(ui, &preview, width)
    };

    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let retained = (low + high).div_ceil(2);
        let job = candidate(retained);
        if ui.fonts(|fonts| fonts.layout_job(job.clone()).rows.len() <= 2) {
            low = retained;
        } else {
            high = retained - 1;
        }
    }
    candidate(low)
}

pub(super) fn path_label(ui: &mut egui::Ui, path: &str) -> egui::Response {
    let width = ui.available_width().max(0.0);
    let job = path_preview(ui, path, width);
    let rows = wrapped_job(ui, "X\nX", width);
    let height = ui.fonts(|fonts| fonts.layout_job(rows).size().y);
    let response = ui
        .allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_height(height);
                ui.add(egui::Label::new(job).wrap())
            },
        )
        .inner;
    path_tooltip(response, path)
}

pub(super) fn wrapped_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let job = wrapped_job(ui, text, ui.available_width());
    ui.add(egui::Label::new(job).wrap())
}

pub(super) fn stable_count_label(ui: &mut egui::Ui, count: u64) -> egui::Response {
    let width = ui.available_width().max(0.0);
    let maximum = wrapped_job(
        ui,
        &format!("{u64_max} entries/directories visited.", u64_max = u64::MAX),
        width,
    );
    let height = ui.fonts(|fonts| fonts.layout_job(maximum).size().y);
    let current = wrapped_job(ui, &format!("{count} entries/directories visited."), width);
    let galley = ui.fonts(|fonts| fonts.layout_job(current));
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    ui.painter()
        .galley(rect.min, galley, ui.visuals().text_color());
    response
}

pub(super) fn path_tooltip(response: egui::Response, text: &str) -> egui::Response {
    let ctx = response.ctx.clone();
    let screen = ctx.screen_rect();
    let id = response.id.with("scrollable-path-tooltip");
    let width = (dialog_max_width(screen.width()) - 16.0).max(1.0);
    let job = wrapped_job_with_style(&ctx.style(), text, width);
    let height = ctx.fonts(|fonts| fonts.layout_job(job).size().y);
    if height <= (screen.height() - 48.0).max(0.0) {
        ctx.data_mut(|data| data.remove::<egui::Rect>(id));
        response.clone().on_hover_ui(|ui| {
            ui.set_max_width(width);
            let job = wrapped_job(ui, text, ui.available_width());
            ui.add(egui::Label::new(job).wrap());
        });
        return response;
    }

    let pointer = ctx.input(|input| input.pointer.hover_pos());
    let pointer_action_on_response = pointer.is_some_and(|pos| {
        response.rect.contains(pos)
            && ctx.input(|input| input.pointer.any_pressed() || input.pointer.any_released())
    });
    let previous = ctx.data(|data| data.get_temp::<egui::Rect>(id));
    let mut open = previous.is_some_and(|rect| {
        pointer.is_some_and(|pos| {
            response.rect.expand(4.0).contains(pos) || rect.expand(4.0).contains(pos)
        })
    });
    if pointer_action_on_response {
        open = false;
    }
    if !open && !pointer_action_on_response && response.hovered() {
        let delay = ctx.style().interaction.tooltip_delay;
        let (still_for, since_click) = ctx.input(|input| {
            (
                input.pointer.time_since_last_movement(),
                input.pointer.time_since_last_click(),
            )
        });
        if still_for >= delay && since_click >= delay {
            open = true;
        } else {
            ctx.request_repaint_after_secs((delay - still_for.min(since_click)).max(0.0));
        }
    }
    if open {
        let above = (response.rect.top() - screen.top() - 20.0).max(0.0);
        let below = (screen.bottom() - response.rect.bottom() - 20.0).max(0.0);
        let max_height = above.max(below);
        let width = (dialog_max_width(screen.width()) - 16.0).max(1.0);
        let x = response.rect.left().clamp(
            screen.left() + 8.0,
            (screen.right() - width - 16.0).max(screen.left() + 8.0),
        );
        let y = if below >= above {
            response.rect.bottom() + 4.0
        } else {
            response.rect.top() - max_height - 4.0
        };
        let popup = egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .constrain(true)
            .show(&ctx, |ui| {
                egui::Frame::popup(&ctx.style()).show(ui, |ui| {
                    ui.set_width(width);
                    egui::ScrollArea::vertical()
                        .id_salt("dialog-path-tooltip-scroll")
                        .max_height((max_height - 16.0).max(0.0))
                        .show(ui, |ui| {
                            let job = wrapped_job(ui, text, ui.available_width());
                            ui.add(egui::Label::new(job).wrap());
                        });
                });
            });
        ctx.data_mut(|data| data.insert_temp(id, popup.response.rect));
    } else {
        ctx.data_mut(|data| data.remove::<egui::Rect>(id));
    }
    response
}

pub(super) fn centered_empty_state(ui: &mut egui::Ui, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.set_max_width(dialog_max_width(ui.ctx().screen_rect().width()));
        ui.add(egui::Label::new(title).wrap());
        if !hint.is_empty() {
            ui.add_space(4.0);
            ui.add(egui::Label::new(hint).wrap());
        }
    });
}
