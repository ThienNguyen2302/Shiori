use super::{
    mode_label, ActiveJob, AdminStatus, ApplicationAction, ApplicationState, Mode, ScanScope,
    CONSENT_COPY, ERROR_COLOR,
};

pub(super) fn draw_top_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    show_modes: bool,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.heading("Shiori");
        if show_modes {
            ui.separator();
            for mode in [Mode::Media, Mode::Docs] {
                if ui
                    .add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                        ui.selectable_label(state.active_mode == mode, mode_label(mode))
                    })
                    .inner
                    .clicked()
                {
                    actions.push(ApplicationAction::SwitchMode(mode));
                }
            }
        }
        draw_admin_status(ui, &state.admin_status);
    });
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
    egui::Window::new("Confirm scan")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(context, |ui| {
            ui.set_min_width(260.0);
            ui.label("Choose how to run this scan:");
            ui.add_space(8.0);
            ui.vertical_centered_justified(|ui| {
                if ui.button("Full Scan (Administrator)").clicked() {
                    actions.push(ApplicationAction::ConfirmAdminScan);
                }
                ui.add_space(4.0);
                if ui.button("Standard Scan").clicked() {
                    actions.push(ApplicationAction::ConfirmStandardScan);
                }
                ui.add_space(4.0);
                if ui.button("Cancel").clicked() {
                    actions.push(ApplicationAction::CancelScanPrompt);
                }
            });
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
    egui::Window::new("Scanning")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(context, |ui| {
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
            ui.label(format!("Target: {target}"));
            // The scanner reports no total, so the bar pulses instead of showing a percentage.
            let pulse = (ui.input(|input| input.time).sin() * 0.5 + 0.5) as f32;
            ui.add(egui::ProgressBar::new(pulse).animate(true));
            ui.label(format!("{count} entries/directories visited."));
            ui.label(format!(
                "Current directory: {}",
                current_directory
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "starting".to_owned())
            ));
            if *cancel_requested {
                ui.label("Cancelling; waiting for the scan to stop...");
            }
            if ui
                .add_enabled(cancel_enabled, egui::Button::new("Cancel"))
                .clicked()
            {
                open = false;
            }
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
    egui::Window::new("File no longer available")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(context, |ui| {
            ui.label(notice);
            if ui.button("Dismiss").clicked() {
                actions.push(ApplicationAction::DismissMissingFileNotice);
            }
        });
    if !open {
        actions.push(ApplicationAction::DismissMissingFileNotice);
    }
}

fn draw_admin_status(ui: &mut egui::Ui, status: &AdminStatus) {
    match status {
        AdminStatus::Elevated => {
            ui.colored_label(egui::Color32::from_rgb(40, 140, 70), status.label());
        }
        AdminStatus::Standard => {
            ui.label(status.label());
        }
        AdminStatus::Unknown(message) => {
            ui.colored_label(ERROR_COLOR, status.label())
                .on_hover_text(message.as_str());
        }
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
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(state.status_message.as_str());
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
