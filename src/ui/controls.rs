use super::dialog_layout::{path_display_label, path_tooltip};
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
        let compact = ui.available_width() < 600.0;
        let height_fraction = if compact { 0.55 } else { 0.42 };
        let maximum_height = if compact { 320.0 } else { 210.0 };
        let control_height = (ui.available_height() * height_fraction)
            .clamp(56.0, maximum_height)
            .min(ui.available_height());
        egui::ScrollArea::vertical()
            .id_salt("scan_controls")
            .max_height(control_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                draw_scan_scope_row(ui, state, actions);
                ui.add_space(controls_style::SECTION_GAP);
                draw_scan_filter_bar(ui, state, actions);
                draw_worker_controls(ui, state, actions);
            });
    });

    draw_warnings(ui, state);
    ui.add_space(4.0);
    draw_results_toolbar(ui, state, actions);
    ui.separator();
    theme::card_frame().show(ui, |ui| draw_results(ui, state, actions));
}

pub(super) fn draw_scan_filter_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let widths = [
        measure_filter_group(ui, state, 0),
        measure_filter_group(ui, state, 1),
        measure_filter_group(ui, state, 2),
        measure_filter_group(ui, state, 3),
        measure_filter_group(ui, state, 4),
    ];
    let rows = filter_rows(ui.available_width(), widths);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing =
            egui::vec2(controls_style::GROUP_GAP, controls_style::GROUP_GAP);
        for row in rows {
            let row_width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, 0.0),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = controls_style::GROUP_GAP;
                    let available = ui.available_width();
                    let paired = row.as_slice() == [1, 2] || row.as_slice() == [3, 4];
                    for &group in &row {
                        if paired {
                            let cell_width = (available - controls_style::GROUP_GAP) / 2.0;
                            ui.allocate_ui_with_layout(
                                egui::vec2(cell_width, 0.0),
                                egui::Layout::left_to_right(egui::Align::Min),
                                |ui| {
                                    ui.set_min_width(cell_width);
                                    draw_filter_group(ui, state, actions, group, widths[group]);
                                },
                            );
                        } else {
                            let width = if group == 0 {
                                let other_widths = row
                                    .iter()
                                    .filter(|&&other| other != 0)
                                    .map(|&other| widths[other])
                                    .sum::<f32>();
                                (available
                                    - other_widths
                                    - controls_style::GROUP_GAP
                                        * row.len().saturating_sub(1) as f32)
                                    .clamp(SEARCH_MIN_WIDTH, SEARCH_MAX_WIDTH)
                            } else {
                                widths[group]
                            };
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 0.0),
                                egui::Layout::left_to_right(egui::Align::Min),
                                |ui| {
                                    ui.set_min_width(width);
                                    draw_filter_group(ui, state, actions, group, width);
                                },
                            );
                        }
                    }
                },
            );
        }
    });
    if let Some(error) = &state.month_filter_error {
        ui.colored_label(ERROR_COLOR, error.as_str());
    }
}

fn draw_scan_scope_row(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = controls_style::GROUP_GAP;
        draw_scan_group(ui, state, actions);
        draw_folder_scope_strip(ui, state, actions);
    });
}

fn filter_rows(available: f32, widths: [f32; 5]) -> Vec<Vec<usize>> {
    let gap = controls_style::GROUP_GAP;
    let fits = |indices: &[usize]| {
        indices.iter().map(|&index| widths[index]).sum::<f32>()
            + gap * indices.len().saturating_sub(1) as f32
            <= available
    };
    if available >= 1000.0 && fits(&[0, 1, 2, 3, 4]) {
        vec![vec![0, 1, 2, 3, 4]]
    } else if available >= 800.0 && fits(&[0, 1, 2, 3]) {
        vec![vec![0, 1, 2, 3], vec![4]]
    } else if available >= 800.0 && fits(&[1, 2, 3, 4]) {
        vec![vec![0], vec![1, 2, 3, 4]]
    } else if available >= 500.0
        && widths[1].max(widths[2]) * 2.0 + gap <= available
        && widths[3].max(widths[4]) * 2.0 + gap <= available
    {
        vec![vec![0], vec![1, 2], vec![3, 4]]
    } else {
        vec![vec![0], vec![1], vec![2], vec![3], vec![4]]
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

fn measure_filter_group(ui: &mut egui::Ui, state: &ApplicationState, group: usize) -> f32 {
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(4096.0, 100.0));
    let mut measure = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("filter_measure", group))
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center))
            .sizing_pass()
            .invisible(),
    );
    draw_filter_group(
        &mut measure,
        state,
        &mut Vec::new(),
        group,
        SEARCH_MIN_WIDTH,
    );
    measure.min_rect().width()
}

fn draw_filter_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
    group: usize,
    search_width: f32,
) {
    match group {
        0 => draw_search_group(ui, state, actions, search_width),
        1 => draw_type_group(ui, state, actions),
        2 => draw_drive_group(ui, state, actions),
        3 => draw_month_group(ui, state, actions),
        4 => draw_action_group(ui, actions),
        _ => unreachable!("filter group index is bounded by the layout"),
    }
}

fn draw_search_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
    width: f32,
) {
    let mut search = state.search.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
        controls_style::input_frame().show(ui, |ui| {
            let response = ui.add_sized(
                [
                    (width - 2.0 * f32::from(controls_style::SEARCH_PADDING_X) - 2.0).max(0.0),
                    ui.spacing().interact_size.y,
                ],
                egui::TextEdit::singleline(&mut search)
                    .margin(egui::Margin {
                        left: 26,
                        right: 4,
                        top: 2,
                        bottom: 2,
                    })
                    .hint_text("Name, extension, or path"),
            );
            let icon_slot = egui::Rect::from_min_max(
                egui::pos2(response.rect.left() - 26.0, response.rect.top()),
                egui::pos2(response.rect.left(), response.rect.bottom()),
            );
            let icon_rect =
                egui::Rect::from_center_size(icon_slot.center(), egui::vec2(14.0, 14.0));
            icons::paint_magnifier(ui.painter(), icon_rect, controls_style::SLATE_500);
            if response.changed() {
                actions.push(ApplicationAction::SetSearch(search));
            }
        });
    });
}

fn draw_type_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
        ui.label(egui::RichText::new("Type").color(controls_style::SLATE_500));
        let categories: &[Category] = match state.active_mode {
            Mode::Media => &[Category::Image, Category::Video],
            Mode::Docs => &[Category::Document],
        };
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

fn draw_drive_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
        ui.label(egui::RichText::new("Drive").color(controls_style::SLATE_500));
        let drives = state.filter_drives();
        let selected_drive = state
            .drive_filter
            .as_ref()
            .map(|drive| drive.display().to_string())
            .unwrap_or_else(|| "All drives".to_owned());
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

fn draw_month_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let mut year = state.month_year.clone();
    let mut month = state.month_number.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
        ui.label(egui::RichText::new("Month").color(controls_style::SLATE_500));
        let year_changed = controls_style::input_frame()
            .show(ui, |ui| {
                ui.add_sized(
                    [
                        controls_style::YEAR_INPUT_WIDTH,
                        ui.spacing().interact_size.y,
                    ],
                    egui::TextEdit::singleline(&mut year)
                        .hint_text("YYYY")
                        .desired_width(controls_style::YEAR_INPUT_WIDTH),
                )
                .changed()
            })
            .inner;
        ui.label(egui::RichText::new("-").color(controls_style::SLATE_500));
        let month_changed = controls_style::input_frame()
            .show(ui, |ui| {
                ui.add_sized(
                    [
                        controls_style::MONTH_INPUT_WIDTH,
                        ui.spacing().interact_size.y,
                    ],
                    egui::TextEdit::singleline(&mut month)
                        .hint_text("MM")
                        .desired_width(controls_style::MONTH_INPUT_WIDTH),
                )
                .changed()
            })
            .inner;
        if year_changed || month_changed {
            actions.push(ApplicationAction::SetMonthFilter { year, month });
        }
    });
}

fn draw_action_group(ui: &mut egui::Ui, actions: &mut Vec<ApplicationAction>) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
        ui.scope(|ui| {
            let widgets = &mut ui.style_mut().visuals.widgets;
            widgets.inactive.weak_bg_fill = controls_style::WHITE;
            widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, controls_style::SLATE_200);
            widgets.hovered.weak_bg_fill = controls_style::SLATE_100;
            widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, controls_style::SLATE_200);
            if ui.button("Clear all filters").clicked() {
                actions.push(ApplicationAction::ClearFilters);
            }
        });
    });
}

fn draw_scan_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let target_text = controls_style::target_chip_text(&state.scan_target);
    controls_style::scan_group_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
            ui.label(egui::RichText::new("Scan target").color(controls_style::SLATE_500));
            controls_style::target_chip_frame().show(ui, |ui| {
                let response = ui.add_sized(
                    [153.0, ui.spacing().interact_size.y],
                    path_display_label(
                        egui::Label::new(
                            egui::RichText::new(target_text.as_str())
                                .font(egui::FontId::monospace(11.0)),
                        )
                        .truncate(),
                    ),
                );
                path_tooltip(response, &target_text);
            });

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
}

fn draw_folder_scope_strip(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    controls_style::folder_filter_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
            ui.label(egui::RichText::new("Results folder").color(controls_style::SLATE_500));
            let folder_label = state
                .parent_filter
                .as_deref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "All folders".to_owned());
            let response = ui.add_sized(
                [120.0, ui.spacing().interact_size.y],
                path_display_label(egui::Label::new(folder_label.clone()).truncate()),
            );
            path_tooltip(response, &folder_label);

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
    let response = if let Some(hint) = &item.hint {
        path_tooltip(response, hint)
    } else {
        response
    };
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
            let directory = current_directory
                .as_deref()
                .map(|path| path.display().to_string());
            let response = ui.add(path_display_label(egui::Label::new(format!(
                "Current directory: {}",
                directory.as_deref().unwrap_or("starting")
            ))));
            if let Some(directory) = &directory {
                path_tooltip(response, directory);
            }
        }
        Some(ActiveJob::Repair {
            mode,
            action,
            path,
            cancel_requested,
        }) => {
            let response = ui.add(path_display_label(egui::Label::new(match action {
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
            })));
            path_tooltip(response, &path.display().to_string());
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

#[cfg(all(test, windows))]
mod path_tooltip_tests {
    use super::*;
    use std::path::PathBuf;

    fn render(
        context: &egui::Context,
        state: &ApplicationState,
        menu_item: Option<&ScanMenuItem>,
        width: f32,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.0),
                )),
                events,
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(item) = menu_item {
                        assert!(!draw_scan_menu_item(ui, item));
                    } else {
                        let mut actions = Vec::new();
                        draw_worker_controls(ui, state, &mut actions);
                        assert!(actions.is_empty());
                    }
                });
            },
        )
    }

    #[test]
    fn worker_and_scan_menu_paths_show_one_full_tooltip() {
        let path = PathBuf::from("C:\\Library\\旅行-folder\\photo.jpg");
        let full = path.display().to_string();
        let mut state = ApplicationState::new(true, vec![], vec![], [true, false]);
        let menu = scan_menu::scan_menu_items(
            &crate::scan_target::ScanTarget::Custom(path.clone()),
            false,
        );
        for (width, case) in [440.0, 900.0]
            .into_iter()
            .flat_map(|width| (0..6).map(move |case| (width, case)))
        {
            state.active_job = match case {
                0 => Some(ActiveJob::Scan {
                    mode: Mode::Media,
                    kind: ScanKind::Full,
                    scopes: vec![],
                    count: 0,
                    current_directory: Some(path.clone()),
                    cancel_requested: false,
                }),
                1..=4 => Some(ActiveJob::Repair {
                    mode: Mode::Media,
                    action: [
                        RepairAction::OpenFile,
                        RepairAction::OpenWith,
                        RepairAction::OpenContainingFolder,
                        RepairAction::OpenFolder,
                    ][case - 1],
                    path: path.clone(),
                    cancel_requested: false,
                }),
                _ => None,
            };
            let item = (case == 5).then_some(&menu[0]);
            let context = egui::Context::default();
            crate::theme::apply(&context);
            context.style_mut(|style| {
                style.interaction.tooltip_delay = 0.0;
                style.interaction.show_tooltips_only_when_still = false;
            });
            let output = render(&context, &state, item, width, vec![], 1.0);
            let pos = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(shape) if shape.galley.job.text.contains(&full) => {
                        Some(shape.pos + egui::vec2(4.0, 4.0))
                    }
                    _ => None,
                })
                .expect("inline path is drawn");
            let _ = render(
                &context,
                &state,
                item,
                width,
                vec![egui::Event::PointerMoved(pos)],
                2.0,
            );
            let output = render(&context, &state, item, width, vec![], 3.0);
            let tooltips = output
                .shapes
                .iter()
                .filter(|clipped| {
                    matches!(&clipped.shape, egui::Shape::Text(shape)
                            if shape.galley.job.text == full && !shape.galley.elided)
                })
                .count();
            assert_eq!(
                tooltips, 1,
                "case {case} at width {width} must show exactly one complete tooltip"
            );
        }
    }
}
