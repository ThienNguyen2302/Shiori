use super::{
    category_label, draw_results, draw_results_toolbar, draw_warnings, mode_label, same_path,
    scan_menu, theme, ActiveJob, ApplicationAction, ApplicationState, Category, Mode, RepairAction,
    ScanKind, ScanMenuAction, ScanMenuItem, ERROR_COLOR, SEARCH_MAX_WIDTH, SEARCH_MIN_WIDTH,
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

pub(super) fn draw_scan_filter_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    draw_filter_controls(ui, state, actions);
    ui.add_space((controls_style::SECTION_GAP - ui.spacing().item_spacing.y).max(0.0));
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
    let available = ui.available_width();
    let mut widths = [0.0; 5];
    for (group, width) in widths.iter_mut().enumerate() {
        let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(4096.0, 100.0));
        let mut measure = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("filter_measure", group))
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center))
                .sizing_pass()
                .invisible(),
        );
        draw_filter_group(&mut measure, state, &mut Vec::new(), group, SEARCH_MIN_WIDTH);
        *width = measure.min_rect().width();
    }

    let gap = controls_style::GROUP_GAP;
    let fits = |groups: &[usize]| {
        groups.iter().map(|&group| widths[group]).sum::<f32>()
            + gap * groups.len().saturating_sub(1) as f32
            <= available
    };
    let rows: &[&[usize]] = if available >= 1000.0 && fits(&[0, 1, 2, 3, 4]) {
        &[&[0, 1, 2, 3, 4]]
    } else if available >= 800.0 && fits(&[0, 1, 2, 3]) {
        &[&[0, 1, 2, 3], &[4]]
    } else if available >= 800.0 && fits(&[1, 2, 3, 4]) {
        &[&[0], &[1, 2, 3, 4]]
    } else if available >= 500.0
        && widths[1].max(widths[2]) * 2.0 + gap <= available
        && widths[3].max(widths[4]) * 2.0 + gap <= available
    {
        &[&[0], &[1, 2], &[3, 4]]
    } else {
        &[&[0], &[1], &[2], &[3], &[4]]
    };

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let paired = rows.len() == 3 && row.len() == 2;
                let search_width = if row.len() == 1 {
                    SEARCH_MAX_WIDTH
                } else {
                    (available
                        - row
                            .iter()
                            .filter(|&&group| group != 0)
                            .map(|&group| widths[group])
                            .sum::<f32>()
                        - gap * row.len().saturating_sub(1) as f32)
                        .clamp(SEARCH_MIN_WIDTH, SEARCH_MAX_WIDTH)
                };
                for &group in *row {
                    let group_width = if paired {
                        (available - gap) / 2.0
                    } else if group == 0 {
                        search_width
                    } else {
                        widths[group]
                    };
                    if group_width > available {
                        egui::ScrollArea::horizontal()
                            .id_salt(("filter_group_scroll", group))
                            .max_width(available)
                            .show(ui, |ui| {
                                draw_filter_group(ui, state, actions, group, search_width);
                            });
                    } else {
                        ui.allocate_ui_with_layout(
                            egui::vec2(group_width, 0.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(group_width);
                                draw_filter_group(ui, state, actions, group, search_width);
                            },
                        );
                    }
                }
            });
        }
    });
}

fn draw_filter_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
    group: usize,
    search_width: f32,
) {
    let mut search = state.search.clone();
    let mut year = state.month_year.clone();
    let mut month = state.month_number.clone();
    match group {
        0 => {
            let search_response = controls_style::input_frame()
                .show(ui, |ui| {
                    ui.set_width(
                        search_width - 2.0 * (f32::from(controls_style::SEARCH_PADDING_X) + 1.0),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        icons::paint_magnifier(ui.painter(), icon_rect, controls_style::SLATE_500);
                        ui.add(
                            egui::TextEdit::singleline(&mut search)
                                .frame(false)
                                .desired_width(ui.available_width())
                                .hint_text("Name, extension, or path"),
                        )
                    })
                    .inner
                })
                .inner
            if search_response.changed() {
                actions.push(ApplicationAction::SetSearch(search));
            }
        }
        1 => {
            let categories: &[Category] = match state.active_mode {
                Mode::Media => &[Category::Image, Category::Video],
                Mode::Docs => &[Category::Document],
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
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
            });
        }
        2 => {
            let drives = state.filter_drives();
            let selected_drive = state
                .drive_filter
                .as_ref()
                .map(|drive| drive.display().to_string())
                .unwrap_or_else(|| "All drives".to_owned());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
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
            });
        }
        3 => {
            let (year_changed, month_changed) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
                    ui.label(egui::RichText::new("Month").color(controls_style::SLATE_500));
                    let year_changed = controls_style::input_frame()
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut year)
                                    .frame(false)
                                    .margin(egui::Margin::ZERO)
                                    .desired_width(controls_style::YEAR_INPUT_WIDTH)
                                    .hint_text("YYYY"),
                            )
                        })
                        .inner
                        .changed();
                    ui.label(egui::RichText::new("-").color(controls_style::SLATE_500));
                    let month_changed = controls_style::input_frame()
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut month)
                                    .frame(false)
                                    .margin(egui::Margin::ZERO)
                                    .desired_width(controls_style::MONTH_INPUT_WIDTH)
                                    .hint_text("MM"),
                            )
                        })
                        .inner
                        .changed();
                    (year_changed, month_changed)
                })
                .inner;
            if year_changed || month_changed {
                actions.push(ApplicationAction::SetMonthFilter { year, month });
            }
        }
        4 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
                let clear_button = egui::Button::new("Clear all filters")
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .fill(controls_style::WHITE)
                    .stroke(egui::Stroke::new(1.0_f32, controls_style::SLATE_200));
                if ui.add(clear_button).clicked() {
                    actions.push(ApplicationAction::ClearFilters);
                }
                draw_scan_group(ui, state, actions);
            });
        }
        _ => unreachable!("invalid filter group"),
    }
}

fn draw_scan_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal(|ui| {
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
                    icons::paint_chevron_down(ui.painter(), chevron_rect, controls_style::WHITE);
                });
            });
        });
    });
}

fn draw_folder_scope_strip(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal_wrapped(|ui| {
        let (folder_label, folder_tooltip) = match state.parent_filter.as_deref() {
            Some(path) => (
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                path.display().to_string(),
            ),
            None => ("All folders".to_owned(), "All folders".to_owned()),
        };
        ui.add_sized(
            [150.0, ui.spacing().interact_size.y],
            egui::Label::new(folder_label).truncate(),
        )
        .on_hover_text(folder_tooltip);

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
