use super::dialog_layout::{
    dialog_max_width, path_display_label, path_label, path_tooltip, stable_count_label,
    wrapped_label,
};
use super::{
    mode_label, ActiveJob, AdminStatus, ApplicationAction, ApplicationState, Mode, ScanScope,
    ScanTarget, CONSENT_COPY, ERROR_COLOR,
};

fn dialog_content_width(context: &egui::Context) -> f32 {
    (dialog_max_width(context.screen_rect().width()) - 16.0).max(0.0)
}

fn bound_dialog<'open>(
    window: egui::Window<'open>,
    context: &egui::Context,
) -> egui::Window<'open> {
    let width = dialog_content_width(context);
    window.default_width(width).max_width(width).constrain(true)
}

pub(super) fn draw_top_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    show_modes: bool,
    actions: &mut Vec<ApplicationAction>,
) {
    let wide = ui.input(|input| input.screen_rect.width() >= 640.0);
    let target = match &state.scan_target {
        ScanTarget::All => "All available drives".to_owned(),
        ScanTarget::Custom(path) => path.display().to_string(),
    };
    let shortened = shorten_header_target(&target);
    let chip_width = (ui
        .painter()
        .layout_no_wrap(
            shortened.clone(),
            egui::FontId::monospace(11.0),
            egui::Color32::WHITE,
        )
        .size()
        .x
        + 18.0)
        .min(260.0);
    let caption_width = if wide {
        ui.painter()
            .layout_no_wrap(
                "Active scan target:".to_owned(),
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            )
            .size()
            .x
            + 8.0
    } else {
        0.0
    };
    let group_width = chip_width + caption_width;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 8.0);
        let available_width = ui.available_width();
        let controls_width = if show_modes && wide {
            (available_width - group_width - ui.spacing().item_spacing.x).max(0.0)
        } else {
            available_width
        };
        ui.allocate_ui_with_layout(
            egui::vec2(controls_width, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                draw_header_icon(ui);
                ui.label(egui::RichText::new("Shiori").size(16.0).strong());
                if show_modes {
                    ui.separator();
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(241, 245, 249))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(226, 232, 240),
                        ))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.spacing_mut().button_padding = egui::vec2(12.0, 4.0);
                                ui.style_mut().text_styles.insert(
                                    egui::TextStyle::Button,
                                    egui::FontId::proportional(12.0),
                                );
                                ui.visuals_mut().selection.bg_fill = crate::theme::ACCENT;
                                ui.visuals_mut().selection.stroke =
                                    egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
                                for mode in [Mode::Media, Mode::Docs] {
                                    if ui
                                        .add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                                            ui.selectable_label(
                                                state.active_mode == mode,
                                                mode_label(mode),
                                            )
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        actions.push(ApplicationAction::SwitchMode(mode));
                                    }
                                }
                            });
                        });
                }
                draw_admin_status(ui, &state.admin_status);
            },
        );

        if show_modes {
            ui.allocate_ui_with_layout(
                egui::vec2(group_width, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if wide {
                        ui.label(
                            egui::RichText::new("Active scan target:")
                                .size(11.0)
                                .color(egui::Color32::from_rgb(148, 163, 184)),
                        );
                    }
                    path_tooltip(
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgb(241, 245, 249))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(226, 232, 240),
                            ))
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.add_sized(
                                    [chip_width - 18.0, 18.0],
                                    path_display_label(
                                        egui::Label::new(
                                            egui::RichText::new(&shortened)
                                                .monospace()
                                                .size(11.0)
                                                .color(egui::Color32::from_rgb(51, 65, 85)),
                                        )
                                        .truncate(),
                                    ),
                                );
                            })
                            .response,
                        &target,
                    );
                },
            );
        }
    });
}

fn shorten_header_target(target: &str) -> String {
    let count = target.chars().count();
    if count <= 34 {
        return target.to_owned();
    }
    let start: String = target.chars().take(16).collect();
    let end: String = target.chars().skip(count - 16).collect();
    format!("{start}…{end}")
}

fn draw_header_icon(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 8.0, egui::Color32::from_rgb(15, 23, 42));
    let p = rect.min + egui::vec2(6.0, 6.0);
    let stroke = egui::Stroke::new(1.4_f32, egui::Color32::WHITE);
    ui.painter().line_segment(
        [p + egui::vec2(3.0, 2.0), p + egui::vec2(14.0, 2.0)],
        stroke,
    );
    ui.painter().line_segment(
        [p + egui::vec2(14.0, 2.0), p + egui::vec2(14.0, 15.0)],
        stroke,
    );
    ui.painter().line_segment(
        [p + egui::vec2(3.0, 2.0), p + egui::vec2(3.0, 14.0)],
        stroke,
    );
    ui.painter().line_segment(
        [p + egui::vec2(3.0, 11.0), p + egui::vec2(14.0, 11.0)],
        stroke,
    );
    ui.painter().line_segment(
        [p + egui::vec2(3.0, 14.0), p + egui::vec2(14.0, 15.0)],
        stroke,
    );
}

pub(super) fn draw_scan_confirmation(
    context: &egui::Context,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    if state.pending_scan.is_none() {
        return;
    }

    let mut open = true;
    bound_dialog(egui::Window::new("Confirm scan"), context)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(context, |ui| {
            let width = dialog_content_width(context);
            ui.set_min_width(260.0_f32.min(width));
            ui.set_width(width);
            ui.add_space(4.0);
            ui.label("Choose how to run this scan:");
            ui.add_space(12.0);
            ui.vertical_centered_justified(|ui| {
                ui.spacing_mut().button_padding.y = 7.0;
                if ui.button("Full Scan (Administrator)").clicked() {
                    actions.push(ApplicationAction::ConfirmAdminScan);
                }
                ui.add_space(6.0);
                if ui.button("Standard Scan").clicked() {
                    actions.push(ApplicationAction::ConfirmStandardScan);
                }
                ui.add_space(6.0);
                if ui.button("Cancel").clicked() {
                    actions.push(ApplicationAction::CancelScanPrompt);
                }
            });
            ui.add_space(4.0);
        });
    if !open {
        actions.push(ApplicationAction::CancelScanPrompt);
    }
}

pub(super) fn scan_popup_close_action(open: bool) -> Option<ApplicationAction> {
    (!open).then_some(ApplicationAction::RequestCancellation)
}

pub(super) fn draw_scan_progress_popup(
    context: &egui::Context,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let Some(ActiveJob::Scan {
        mode,
        scopes,
        count,
        current_directory,
        cancel_requested,
        ..
    }) = &state.active_job
    else {
        return;
    };

    let target = scopes
        .iter()
        .map(|scope| match scope {
            ScanScope::Recursive(path) | ScanScope::Direct(path) => path.display().to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    let cancel_enabled = state.scan_cancel_controls_enabled();
    let mut open = true;
    let width = dialog_content_width(context);
    bound_dialog(egui::Window::new("Scanning"), context)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(context, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.heading(format!("Scanning {} mode", mode_label(*mode)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(cancel_enabled, egui::Button::new("X"))
                        .clicked()
                    {
                        open = false;
                    }
                });
            });
            ui.add_space(4.0);
            path_label(ui, &format!("Target: {target}"));
            ui.add_space(4.0);
            // The scanner reports no total, so the bar pulses instead of showing a percentage.
            let pulse = (ui.input(|input| input.time).sin() * 0.5 + 0.5) as f32;
            let progress_width = (ui.available_width() - 12.0).max(0.0);
            ui.add(
                egui::ProgressBar::new(pulse)
                    .desired_width(progress_width)
                    .animate(true),
            );
            ui.add_space(4.0);
            stable_count_label(ui, *count);
            ui.add_space(4.0);
            path_label(
                ui,
                &format!(
                    "Current directory: {}",
                    current_directory
                        .as_deref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "starting".to_owned())
                ),
            );
            if *cancel_requested {
                ui.label("Cancelling; waiting for the scan to stop...");
            }
            ui.add_space(4.0);
            if ui
                .add_enabled(cancel_enabled, egui::Button::new("Cancel"))
                .clicked()
            {
                open = false;
            }
            ui.add_space(4.0);
        });
    if let Some(action) = scan_popup_close_action(open) {
        actions.push(action);
    }
    context.request_repaint();
}

pub(super) fn draw_missing_file_notice(
    context: &egui::Context,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let Some(notice) = state.missing_file_notice.as_deref() else {
        return;
    };

    let mut open = true;
    let width = dialog_content_width(context);
    bound_dialog(egui::Window::new("File no longer available"), context)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(context, |ui| {
            ui.set_width(width);
            egui::ScrollArea::vertical()
                .id_salt("missing-file-notice-scroll")
                .max_height((context.screen_rect().height() - 160.0).max(0.0))
                .show(ui, |ui| {
                    wrapped_label(ui, notice);
                });
            if ui.button("Dismiss").clicked() {
                actions.push(ApplicationAction::DismissMissingFileNotice);
            }
        });
    if !open {
        actions.push(ApplicationAction::DismissMissingFileNotice);
    }
}

fn draw_admin_status(ui: &mut egui::Ui, status: &AdminStatus) {
    let (fill, border, text, dot) = match status {
        AdminStatus::Elevated => (
            egui::Color32::from_rgb(236, 253, 245),
            egui::Color32::from_rgb(167, 243, 208),
            egui::Color32::from_rgb(4, 120, 87),
            egui::Color32::from_rgb(16, 185, 129),
        ),
        AdminStatus::Standard => (
            egui::Color32::from_rgb(241, 245, 249),
            egui::Color32::from_rgb(226, 232, 240),
            egui::Color32::from_rgb(71, 85, 105),
            egui::Color32::from_rgb(148, 163, 184),
        ),
        AdminStatus::Unknown(_) => (
            egui::Color32::from_rgb(254, 242, 242),
            egui::Color32::from_rgb(254, 202, 202),
            ERROR_COLOR,
            ERROR_COLOR,
        ),
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(20))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, dot);
                ui.label(egui::RichText::new(status.label()).size(12.0).color(text));
            });
        })
        .response;
    if let AdminStatus::Unknown(message) = status {
        path_tooltip(response, message);
    }
}

pub(super) fn draw_status_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    show_message: bool,
    show_results: bool,
) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(state.admin_status.label());
        if show_results {
            ui.separator();
            ui.label(page_summary(state));
        }
        ui.separator();
        ui.label(match &state.active_job {
            Some(ActiveJob::Scan { .. }) => "Scanning",
            Some(ActiveJob::Repair { .. }) => "Opening",
            None => "Idle",
        });
        if show_message {
            ui.separator();
            let text = egui::RichText::new(state.status_message.as_str());
            let text = if state.status_is_error {
                text.color(ERROR_COLOR)
            } else {
                text
            };
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let response = ui.add(path_display_label(egui::Label::new(text).truncate()));
                path_tooltip(response, state.status_message.as_str());
            });
        }
    });
}

pub(super) fn page_summary(state: &ApplicationState) -> String {
    let (current, last) = if state.total_results == 0 {
        (0, 0)
    } else {
        (state.page_index + 1, state.last_page_index() + 1)
    };
    format!(
        "{} result(s) | page {current} of {last}",
        state.total_results
    )
}

pub(super) fn draw_warnings(ui: &mut egui::Ui, state: &ApplicationState) {
    if state.warning_messages.is_empty() {
        return;
    }
    ui.collapsing(
        format!(
            "Warnings ({})",
            state.warning_messages.len() + state.warning_overflow
        ),
        |ui| {
            for warning in &state.warning_messages {
                ui.label(warning.as_str());
            }
            if state.warning_overflow > 0 {
                ui.label(format!(
                    "…and {} additional warning(s).",
                    state.warning_overflow
                ));
            }
        },
    );
}

pub(super) fn draw_setup(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.heading("First-run setup");
    ui.label(CONSENT_COPY);
    ui.separator();
    ui.label(format!(
        "The first scan will index only {} files. Use the mode switch in the top bar to change it.",
        mode_label(state.active_mode)
    ));

    let mut consent = state.setup_consent;
    if ui
        .checkbox(
            &mut consent,
            "I consent to local-only metadata indexing under the terms above.",
        )
        .changed()
    {
        actions.push(ApplicationAction::SetSetupConsent(consent));
    }

    ui.heading("Select drives");
    if state.available_drives.is_empty() {
        ui.colored_label(ERROR_COLOR, "No drive roots are currently available.");
    } else {
        for drive in &state.available_drives {
            let mut selected = state.draft_drive_selected(drive);
            if ui
                .checkbox(&mut selected, drive.display().to_string())
                .changed()
            {
                actions.push(ApplicationAction::ToggleDriveSelection(
                    drive.clone(),
                    selected,
                ));
            }
        }
    }

    let ready =
        state.setup_consent && !state.draft_selected_drives.is_empty() && !state.setup_pending;
    if ui
        .add_enabled(
            ready,
            egui::Button::new(format!(
                "Confirm and start {} scan",
                mode_label(state.active_mode)
            )),
        )
        .clicked()
    {
        actions.push(ApplicationAction::ConfirmSetup);
    }
    ui.label("Consent and drive choices are persisted only after this confirmation.");
}
