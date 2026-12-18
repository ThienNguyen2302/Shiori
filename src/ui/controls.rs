use super::{
    category_label, draw_results, draw_results_toolbar, draw_warnings, mode_label, same_path,
    scan_menu, theme, ActiveJob, ApplicationAction, ApplicationState, Category, Mode, RepairAction,
    ScanKind, ScanMenuAction, ScanMenuItem, ScanTarget, ERROR_COLOR,
    FILTER_CONTROLS_RESERVED_WIDTH, SCAN_GROUP_DEFAULT_WIDTH, SEARCH_MAX_WIDTH, SEARCH_MIN_WIDTH,
    SPLIT_ROW_MIN_WIDTH,
};
use super::{controls_style, icons};

pub(super) fn draw_main(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let control_height = (ui.available_height() * 0.42)
            .clamp(56.0, 210.0)
            .min(ui.available_height());
        egui::ScrollArea::vertical()
            .id_salt("scan_controls")
            .max_height(control_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                draw_scan_filter_bar(ui, state, actions);
                draw_worker_controls(ui, state, actions);
            });
    });
    draw_warnings(ui, state);
    ui.add_space(4.0);
    draw_results_toolbar(ui, state, actions);
    ui.separator();
    theme::card_frame().show(ui, |ui| {
        draw_results(ui, state, actions);
    });
}

fn draw_scan_filter_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    draw_split_row(
        ui,
        actions,
        scan_group_width(ui),
        |ui, actions| draw_filter_controls(ui, state, actions),
        |ui, actions| draw_scan_group(ui, state, actions),
    );
    draw_folder_scope_strip(ui, state, actions);
    if let Some(error) = &state.month_filter_error {
        ui.colored_label(ERROR_COLOR, error.as_str());
    }
}

pub(super) fn draw_split_row(
    ui: &mut egui::Ui,
    actions: &mut Vec<ApplicationAction>,
    right_width: f32,
    add_left: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
    add_right: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
) {
    let row_height = ui.spacing().interact_size.y;

    if ui.available_width() < SPLIT_ROW_MIN_WIDTH {
        ui.vertical(|ui| {
            add_left(ui, actions);
            let row_width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, row_height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| add_right(ui, actions),
            );
        });
        return;
    }

    ui.horizontal(|ui| {
        let left_width =
            (ui.available_width() - right_width - ui.spacing().item_spacing.x).max(0.0);
        ui.allocate_ui(egui::vec2(left_width, 0.0), |ui| {
            ui.horizontal_wrapped(|ui| add_left(ui, actions));
        });
        ui.allocate_ui_with_layout(
            egui::vec2(right_width, row_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| add_right(ui, actions),
        );
    });
}

fn draw_filter_controls(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let mut search = state.search.clone();
    let mut year = state.month_year.clone();
    let mut month = state.month_number.clone();
    let search_width = (ui.available_width() - FILTER_CONTROLS_RESERVED_WIDTH)
        .clamp(SEARCH_MIN_WIDTH, SEARCH_MAX_WIDTH);
    ui.horizontal_wrapped(|ui| {
        let search_response = ui.add(
            egui::TextEdit::singleline(&mut search)
                .desired_width(search_width)
                .margin(egui::Margin {
                    left: 26,
                    right: 4,
                    top: 2,
                    bottom: 2,
                })
                .hint_text("Name, extension, or path"),
        );
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(
                search_response.rect.left() + 13.0,
                search_response.rect.center().y,
            ),
            egui::vec2(14.0, 14.0),
        );
        icons::paint_magnifier(ui.painter(), icon_rect, controls_style::SLATE_500);
        if search_response.changed() {
            actions.push(ApplicationAction::SetSearch(search));
        }

        let categories: &[Category] = match state.active_mode {
            Mode::Media => &[Category::Image, Category::Video],
            Mode::Docs => &[Category::Document],
        };
        ui.label(egui::RichText::new("Type").color(controls_style::SLATE_500));
        egui::ComboBox::from_id_salt("Type")
            .selected_text(state.category_filter.map(category_label).unwrap_or("All"))
            .width(78.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.category_filter.is_none(), "All")
                    .clicked()
                {
                    actions.push(ApplicationAction::SetCategory(None));
                }
                for category in categories {
                    if ui
                        .selectable_label(
                            state.category_filter == Some(*category),
                            category_label(*category),
                        )
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetCategory(Some(*category)));
                    }
                }
            });

        let drives = state.filter_drives();
        let selected_drive = state
            .drive_filter
            .as_ref()
            .map(|drive| drive.display().to_string())
            .unwrap_or_else(|| "All drives".to_owned());
        ui.label(egui::RichText::new("Drive").color(controls_style::SLATE_500));
        egui::ComboBox::from_id_salt("Drive")
            .selected_text(selected_drive)
            .width(84.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.drive_filter.is_none(), "All drives")
                    .clicked()
                {
                    actions.push(ApplicationAction::SetDriveFilter(None));
                }
                for drive in drives {
                    let selected = state
                        .drive_filter
                        .as_ref()
                        .is_some_and(|filter| same_path(filter, &drive));
                    if ui
                        .selectable_label(selected, drive.display().to_string())
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetDriveFilter(Some(drive)));
                    }
                }
            });

        let label_width: f32 = ["Month", "-"]
            .into_iter()
            .map(|text| {
                egui::WidgetText::from(text)
                    .into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::FontSelection::Default,
                    )
                    .size()
                    .x
            })
            .sum();
        // The two text edits each have margin on either side, so their widths are measured with it.
        let month_group_width =
            label_width + 56.0 + 44.0 + 16.0 + 3.0 * ui.spacing().item_spacing.x;
        let (year_changed, month_changed) = ui
            .allocate_ui_with_layout(
                egui::vec2(month_group_width, ui.spacing().interact_size.y),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(egui::RichText::new("Month").color(controls_style::SLATE_500));
                    let year_changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut year)
                                .desired_width(56.0)
                                .hint_text("YYYY"),
                        )
                        .changed();
                    ui.label(egui::RichText::new("-").color(controls_style::SLATE_500));
                    let month_changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut month)
                                .desired_width(44.0)
                                .hint_text("MM"),
                        )
                        .changed();
                    (year_changed, month_changed)
                },
            )
            .inner;
        if year_changed || month_changed {
            actions.push(ApplicationAction::SetMonthFilter { year, month });
        }

        ui.scope(|ui| {
            let widgets = &mut ui.style_mut().visuals.widgets;
            widgets.inactive.weak_bg_fill = controls_style::WHITE;
            widgets.inactive.bg_stroke = egui::Stroke::new(1.0, controls_style::SLATE_200);
            widgets.hovered.weak_bg_fill = controls_style::SLATE_100;
            widgets.hovered.bg_stroke = egui::Stroke::new(1.0, controls_style::SLATE_200);
            if ui.button("Clear all filters").clicked() {
                actions.push(ApplicationAction::ClearFilters);
            }
        });
    });
}

fn scan_group_width_id() -> egui::Id {
    egui::Id::new("scan_group_natural_width")
}

fn scan_group_width(ui: &egui::Ui) -> f32 {
    ui.ctx()
        .data(|data| data.get_temp::<f32>(scan_group_width_id()))
        .unwrap_or(SCAN_GROUP_DEFAULT_WIDTH)
}

fn draw_scan_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let target_text = controls_style::target_chip_text(&state.scan_target);
    let frame_response = controls_style::scan_group_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            if controls_style::target_chip_visible(ui.ctx().screen_rect().width()) {
                controls_style::target_chip_frame().show(ui, |ui| {
                    ui.add_sized(
                        [153.0, ui.spacing().interact_size.y],
                        egui::Label::new(
                            egui::RichText::new(target_text.as_str())
                                .font(egui::FontId::monospace(11.0)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(target_text.as_str());
                });
            }

            theme::primary_scope(ui, |ui| {
                let items =
                    scan_menu::scan_menu_items(&state.scan_target, state.scan_controls_disabled());
                ui.add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = egui::vec2(30.0, 5.0);
                        let button = ui.menu_button("Scan", |ui| {
                            ui.set_min_width(288.0);
                            for item in &items {
                                if draw_scan_menu_item(ui, item) {
                                    actions.push(scan_menu_action(item.action));
                                    ui.close_menu();
                                }
                            }
                        });
                        let rect = button.response.rect;
                        let play_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 14.0, rect.center().y),
                            egui::vec2(12.0, 12.0),
                        );
                        let chevron_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            egui::vec2(10.0, 10.0),
                        );
                        icons::paint_play(ui.painter(), play_rect, controls_style::WHITE);
                        icons::paint_chevron_down(
                            ui.painter(),
                            chevron_rect,
                            controls_style::WHITE,
                        );
                    });
                });
            });
        });
    });
    ui.ctx().data_mut(|data| {
        data.insert_temp(scan_group_width_id(), frame_response.response.rect.width());
    });
}

fn draw_folder_scope_strip(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal_wrapped(|ui| {
        let folder_label = state
            .parent_filter
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "All folders".to_owned());
        ui.add_sized(
            [150.0, ui.spacing().interact_size.y],
            egui::Label::new(folder_label.clone()).truncate(),
        )
        .on_hover_text(folder_label);

        if ui
            .add_enabled(
                state.selection.is_some() && !state.scan_controls_disabled(),
                egui::Button::new("Use selected folder"),
            )
            .clicked()
        {
            if let Some(parent) = state
                .selection
                .as_ref()
                .map(|entry| entry.parent_folder.clone())
            {
                actions.push(ApplicationAction::SetParentFilter(Some(parent)));
            }
        }
        if state.parent_filter.is_some() {
            if ui
                .add_enabled(
                    !state.scan_controls_disabled(),
                    egui::Button::new("Open folder"),
                )
                .clicked()
            {
                actions.push(ApplicationAction::OpenFilterFolder);
            }
            if ui.button("Clear folder").clicked() {
                actions.push(ApplicationAction::SetParentFilter(None));
            }
        }
    });
}

fn draw_scan_menu_item(ui: &mut egui::Ui, item: &ScanMenuItem) -> bool {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &item.title,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(14.0),
            color: egui::Color32::from_rgb(15, 23, 42),
            ..Default::default()
        },
    );
    if let Some(hint) = &item.hint {
        job.append(
            &format!("\n{hint}"),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(12.0),
                color: controls_style::SLATE_500,
                ..Default::default()
            },
        );
    }
    let response = ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        widgets.hovered.weak_bg_fill = controls_style::SKY_50;
        widgets.hovered.bg_fill = controls_style::SKY_50;
        ui.add_enabled(
            item.enabled,
            egui::Button::new(job)
                .min_size(egui::vec2(272.0, 36.0))
                .wrap(),
        )
    });
    let response = response.inner;
    if let Some(hint) = &item.hint {
        response.clone().on_hover_text(hint);
    }
    response.clicked()
}

fn scan_menu_action(action: ScanMenuAction) -> ApplicationAction {
    match action {
        ScanMenuAction::RescanCurrentTarget => ApplicationAction::RequestFullRescan,
        ScanMenuAction::ScanAllDrives => ApplicationAction::ChooseAll,
        ScanMenuAction::ChooseFolder => ApplicationAction::RequestCustomPicker,
    }
}

fn draw_worker_controls(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    match &state.active_job {
        Some(ActiveJob::Scan {
            mode,
            kind,
            count,
            current_directory,
            ..
        }) => {
            let scope = match kind {
                ScanKind::Full => "scan target and descendants",
                ScanKind::SelectedFolder => "selected folder and descendants",
            };
            ui.label(format!(
                "Scanning {} mode in {scope}: {count} entries/directories visited.",
                mode_label(*mode)
            ));
            ui.label(format!(
                "Current directory: {}",
                current_directory
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "starting".to_owned())
            ));
        }
        Some(ActiveJob::Repair {
            mode,
            action,
            path,
            cancel_requested,
        }) => {
            ui.label(match action {
                RepairAction::OpenFile => {
                    format!(
                        "Opening {} file and repairing if needed: {}",
                        mode_label(*mode),
                        path.display()
                    )
                }
                RepairAction::OpenWith => {
                    format!(
                        "Choosing an app for {} file: {}",
                        mode_label(*mode),
                        path.display()
                    )
                }
                RepairAction::OpenContainingFolder => {
                    format!(
                        "Opening containing folder for {} file: {}",
                        mode_label(*mode),
                        path.display()
                    )
                }
                RepairAction::OpenFolder => format!("Opening folder: {}", path.display()),
            });
            if ui
                .add_enabled(!*cancel_requested, egui::Button::new("Cancel open/repair"))
                .clicked()
            {
                actions.push(ApplicationAction::RequestCancellation);
            }
        }
        None => {}
    }
}
