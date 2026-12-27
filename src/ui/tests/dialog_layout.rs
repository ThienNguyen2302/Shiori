use super::*;
use crate::ui::dialog_layout::dialog_max_width;
use crate::ui::results::draw_results;

const WIDTHS: [f32; 4] = [1280.0, 900.0, 760.0, 440.0];
const UNSCANNED: &str =
    "This mode has no indexed results yet. Start its scan explicitly when ready.";
const FILTERED: &str = "No indexed results match the current filters.";
const SCANNING: &str = "Scanning… Results update after a successful scan.";

fn render_results(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
) -> egui::FullOutput {
    context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw_results(ui, state, &mut Vec::new());
            });
        },
    )
}

fn text_shape<'a>(output: &'a egui::FullOutput, text: &str) -> &'a egui::epaint::TextShape {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing text: {text}"))
}

fn assert_centered_text(output: &egui::FullOutput, text: &str, width: f32) -> f32 {
    let shape = text_shape(output, text);
    let left = shape.pos.x + shape.galley.rect.left();
    let right = shape.pos.x + shape.galley.rect.right();
    let center = shape.pos.x + shape.galley.rect.center().x;
    assert!((center - width / 2.0).abs() < 12.0);
    assert!(left >= 16.0);
    assert!(right <= width - 16.0);
    left
}

#[test]
fn dialog_width_keeps_margins_and_caps_wide_viewports() {
    for (viewport, expected) in [
        (1280.0, 480.0),
        (900.0, 480.0),
        (760.0, 480.0),
        (440.0, 408.0),
        (32.0, 0.0),
        (0.0, 0.0),
    ] {
        assert_eq!(dialog_max_width(viewport), expected);
    }
}

fn scan(mode: Mode) -> ActiveJob {
    ActiveJob::Scan {
        mode,
        kind: ScanKind::Full,
        scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))],
        count: 0,
        current_directory: None,
        cancel_requested: false,
    }
}

#[test]
fn empty_results_use_the_correct_state_and_stay_centered() {
    for width in WIDTHS {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state(Mode::Media);
        state.results.clear();
        state.mode_scan_state = [false, false];

        let output = render_results(&context, &state, width);
        assert_centered_text(&output, UNSCANNED, width);
        assert_centered_text(&output, "Choose a scan target when you are ready.", width);

        state.mode_scan_state = [true, false];
        let output = render_results(&context, &state, width);
        assert_centered_text(&output, FILTERED, width);
        assert_centered_text(&output, "Try changing or clearing the filters.", width);

        state.active_job = Some(scan(Mode::Media));
        let output = render_results(&context, &state, width);
        assert_centered_text(&output, SCANNING, width);

        state.active_job = Some(scan(Mode::Docs));
        let output = render_results(&context, &state, width);
        text_shape(&output, FILTERED);
        assert!(!output.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Text(shape) if shape.galley.job.text == SCANNING
        )));

        state.mode_scan_state = [false, false];
        state.active_job = Some(ActiveJob::Repair {
            mode: Mode::Media,
            action: RepairAction::OpenFile,
            path: PathBuf::from(r"C:\Photos\photo.jpg"),
            cancel_requested: false,
        });
        let output = render_results(&context, &state, width);
        assert_centered_text(&output, UNSCANNED, width);
        assert_centered_text(&output, "Choose a scan target when you are ready.", width);
        assert!(!output.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Text(shape) if shape.galley.job.text == SCANNING
        )));

        state.active_job = None;
        state.results_view = ResultsView::FlatList;
        let flat_list = render_results(&context, &state, width);
        let flat_position = assert_centered_text(&flat_list, UNSCANNED, width);
        let flat_hint = assert_centered_text(
            &flat_list,
            "Choose a scan target when you are ready.",
            width,
        );
        state.results_view = ResultsView::FolderTree;
        let folder_tree = render_results(&context, &state, width);
        let tree_position = assert_centered_text(&folder_tree, UNSCANNED, width);
        assert!((flat_position - tree_position).abs() < 0.5);
        let tree_hint = assert_centered_text(
            &folder_tree,
            "Choose a scan target when you are ready.",
            width,
        );
        assert!((flat_hint - tree_hint).abs() < 0.5);
    }
}

fn render_dialogs(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    render_dialogs_at(context, state, width, events, 1.0)
}

fn render_dialogs_at(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    events: Vec<egui::Event>,
    time: f64,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    let mut actions = Vec::new();
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ctx| {
            crate::ui::dialogs::draw_scan_confirmation(ctx, state, &mut actions);
            crate::ui::dialogs::draw_scan_progress_popup(ctx, state, &mut actions);
            crate::ui::dialogs::draw_missing_file_notice(ctx, state, &mut actions);
        },
    );
    (output, actions)
}

fn dialog_context() -> egui::Context {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    context
}

fn scan_state() -> ApplicationState {
    let mut state = initialized_state(Mode::Media);
    state.pending_scan = Some(ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))],
    });
    state
}

fn progress_state(count: u64, path: PathBuf) -> ApplicationState {
    let mut state = initialized_state(Mode::Media);
    state.active_job = Some(ActiveJob::Scan {
        mode: Mode::Media,
        kind: ScanKind::Full,
        scopes: vec![ScanScope::Recursive(path.clone())],
        count,
        current_directory: Some(path),
        cancel_requested: false,
    });
    state
}

fn notice_state(notice: String) -> ApplicationState {
    let mut state = initialized_state(Mode::Media);
    state.missing_file_notice = Some(notice);
    state
}

fn exact_text_shape<'a>(output: &'a egui::FullOutput, text: &str) -> &'a egui::epaint::TextShape {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing text: {text}"))
}

fn assert_text_is_clipped_to_screen(output: &egui::FullOutput, text: &str, width: f32) {
    let clipped = output
        .shapes
        .iter()
        .find(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Text(shape) if shape.galley.job.text == text
            )
        })
        .unwrap_or_else(|| panic!("missing text: {text}"));
    let egui::Shape::Text(shape) = &clipped.shape else {
        unreachable!();
    };
    let rect = egui::Rect::from_min_size(shape.pos, shape.galley.size());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
    assert!(
        clipped.clip_rect.contains_rect(rect),
        "{text:?} painted outside its clip: {rect:?} / {:?}",
        clipped.clip_rect
    );
    assert!(
        screen.contains_rect(rect),
        "{text:?} painted outside the viewport: {rect:?}"
    );
}

fn assert_window_is_inside_screen(context: &egui::Context, title: &str, width: f32) {
    let rect = context
        .memory(|memory| memory.area_rect(egui::Id::new(title)))
        .unwrap_or_else(|| panic!("missing window: {title}"));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
    assert!(
        screen.contains_rect(rect),
        "{title} window extends beyond {width}px viewport: {rect:?}"
    );
}

fn stable_count_rect(width: f32, count: u64) -> egui::Rect {
    let context = dialog_context();
    let mut rect = None;
    let content_width = (dialog_max_width(width) - 16.0).max(0.0);
    let _ = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(content_width);
                rect = Some(crate::ui::dialog_layout::stable_count_label(ui, count).rect);
            });
        },
    );
    rect.unwrap()
}

fn scan_action_for(text: &str) -> fn(&ApplicationAction) -> bool {
    match text {
        "Full Scan (Administrator)" => {
            |action| matches!(action, ApplicationAction::ConfirmAdminScan)
        }
        "Standard Scan" => |action| matches!(action, ApplicationAction::ConfirmStandardScan),
        "Cancel" => |action| matches!(action, ApplicationAction::CancelScanPrompt),
        _ => unreachable!(),
    }
}

fn click_dialog_text(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    text: &str,
) -> Vec<ApplicationAction> {
    for _ in 0..3 {
        let _ = render_dialogs(context, state, width, Vec::new());
    }
    let (output, _) = render_dialogs(context, state, width, Vec::new());
    let shape = exact_text_shape(&output, text);
    let position = shape.pos + egui::vec2(4.0, 4.0);
    let _ = render_dialogs(
        context,
        state,
        width,
        vec![egui::Event::PointerMoved(position)],
    );
    let pointer = |pressed| egui::Event::PointerButton {
        pos: position,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = render_dialogs(context, state, width, vec![pointer(true)]);
    let (_, actions) = render_dialogs(context, state, width, vec![pointer(false)]);
    actions
}

#[test]
fn dialogs_bound_painted_text_at_each_supported_width() {
    let unicode_path = PathBuf::from(format!(
        "C:\\Photos\\{}\\{}",
        "旅行-é".repeat(240),
        "長い名前".repeat(240)
    ));

    for width in WIDTHS {
        let context = dialog_context();
        let state = scan_state();
        let _ = render_dialogs(&context, &state, width, Vec::new());
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "Confirm scan", width);
        let positions = [
            exact_text_shape(&output, "Full Scan (Administrator)").pos.y,
            exact_text_shape(&output, "Standard Scan").pos.y,
            exact_text_shape(&output, "Cancel").pos.y,
        ];
        assert!(positions[0] < positions[1] && positions[1] < positions[2]);
        for label in [
            "Full Scan (Administrator)",
            "Standard Scan",
            "Cancel",
            "Choose how to run this scan:",
        ] {
            assert_text_is_clipped_to_screen(&output, label, width);
        }

        let context = dialog_context();
        let state = progress_state(u64::MAX, unicode_path.clone());
        let _ = render_dialogs(&context, &state, width, Vec::new());
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "Scanning", width);
        let visible_path_labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape)
                    if shape.galley.job.text.starts_with("Target: ")
                        || shape.galley.job.text.starts_with("Current directory: ") =>
                {
                    Some((clipped, shape))
                }
                _ => None,
            })
            .collect();
        assert_eq!(visible_path_labels.len(), 2);
        for (clipped, shape) in visible_path_labels {
            let rect = egui::Rect::from_min_size(shape.pos, shape.galley.size());
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
            assert!(clipped.clip_rect.contains_rect(rect));
            assert!(screen.contains_rect(rect));
            assert!(shape.galley.rows.len() <= 2);
            assert!(shape.galley.job.text.contains('…'));
        }
        let Some(ActiveJob::Scan { scopes, .. }) = &state.active_job else {
            panic!("scan state is preserved while rendering");
        };
        assert_eq!(
            scopes,
            &[ScanScope::Recursive(unicode_path.clone())],
            "rendering must not replace the actionable scan path"
        );
        let count_text = format!("{u64_max} entries/directories visited.", u64_max = u64::MAX);
        assert_text_is_clipped_to_screen(&output, &count_text, width);
        let max_count_shape = exact_text_shape(&output, &count_text);
        let max_count_position = max_count_shape.pos;
        let bar = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape) if (shape.rect.height() - 18.0).abs() < 1.0 => {
                    Some(shape.rect)
                }
                _ => None,
            })
            .find(|rect| rect.width() > 96.0)
            .expect("progress bar track is painted");

        for count in [0, 999, 1_000_000, u64::MAX] {
            let context = dialog_context();
            let state = progress_state(count, unicode_path.clone());
            let _ = render_dialogs(&context, &state, width, Vec::new());
            let (output, _) = render_dialogs(&context, &state, width, Vec::new());
            let current_count = format!("{count} entries/directories visited.");
            let count_shape = exact_text_shape(&output, &current_count);
            assert!((count_shape.pos.x - max_count_position.x).abs() < 0.5);
            assert!((count_shape.pos.y - max_count_position.y).abs() < 0.5);
            let current_bar = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(shape) if (shape.rect.height() - 18.0).abs() < 1.0 => {
                        Some(shape.rect)
                    }
                    _ => None,
                })
                .find(|rect| rect.width() > 96.0)
                .expect("progress bar track is painted");
            assert!((current_bar.left() - bar.left()).abs() < 0.5);
            assert!((current_bar.right() - bar.right()).abs() < 0.5);
        }

        let context = dialog_context();
        let state = notice_state("File no longer available.".to_owned());
        let _ = render_dialogs(&context, &state, width, Vec::new());
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "File no longer available", width);
        assert!(
            exact_text_shape(&output, "Dismiss").pos.y
                > exact_text_shape(&output, "File no longer available.").pos.y
        );
        assert_text_is_clipped_to_screen(&output, "File no longer available.", width);
        assert_text_is_clipped_to_screen(&output, "Dismiss", width);
    }
}

#[test]
fn path_tooltip_keeps_complete_unicode_text_and_count_rows_are_stable() {
    let path = format!(
        "C:\\Photos\\{}\\{}",
        "旅行-é".repeat(240),
        "長い名前".repeat(240)
    );
    let width = 440.0;
    let context = dialog_context();
    let state = progress_state(999, PathBuf::from(&path));
    let _ = render_dialogs(&context, &state, width, Vec::new());
    let (output, _) = render_dialogs(&context, &state, width, Vec::new());
    let path_shape = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.starts_with("Target: ") => {
                Some(shape)
            }
            _ => None,
        })
        .expect("target preview is painted");
    let pointer = path_shape.pos + egui::vec2(2.0, 2.0);
    let _ = render_dialogs_at(
        &context,
        &state,
        width,
        vec![egui::Event::PointerMoved(pointer)],
        2.0,
    );
    let (tooltip, actions) = render_dialogs_at(&context, &state, width, Vec::new(), 3.0);
    assert!(actions.is_empty());
    let full_target = format!("Target: {path}");
    let count = tooltip.shapes.iter().filter(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Text(shape) if shape.galley.job.text == full_target && !shape.galley.elided
    )).count();
    assert_eq!(count, 1);

    for viewport in WIDTHS {
        let rects: Vec<_> = [0, 999, 1_000_000, u64::MAX]
            .into_iter()
            .map(|count| stable_count_rect(viewport, count))
            .collect();
        for rect in &rects[1..] {
            assert!((rect.left() - rects[0].left()).abs() < 0.5);
            assert!((rect.right() - rects[0].right()).abs() < 0.5);
            assert!((rect.top() - rects[0].top()).abs() < 0.5);
            assert!((rect.bottom() - rects[0].bottom()).abs() < 0.5);
        }
    }
}

#[test]
fn tall_path_first_popup_frame_has_no_empty_egui_tooltip() {
    fn render_frame(
        context: &egui::Context,
        text: &str,
        time: f64,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, egui::Rect, egui::Id) {
        let mut rect = egui::Rect::NOTHING;
        let mut id = egui::Id::NULL;
        let output = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(440.0, 600.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.label("Hover target");
                    rect = response.rect;
                    id = response.id;
                    super::super::dialog_layout::path_tooltip(response, text);
                });
            },
        );
        (output, rect, id)
    }

    let context = egui::Context::default();
    crate::theme::apply(&context);
    let text = format!("C:\\{}", "long-directory\\".repeat(500));
    let (_, target_rect, target_id) = render_frame(&context, &text, 1.0, vec![]);
    let pos = target_rect.center();
    let _ = render_frame(&context, &text, 2.0, vec![egui::Event::PointerMoved(pos)]);
    let (popup_frame, _, _) = render_frame(&context, &text, 3.0, vec![]);
    assert_eq!(
        popup_frame
            .shapes
            .iter()
            .filter(|clipped| matches!(
                &clipped.shape,
                egui::Shape::Text(shape) if shape.galley.job.text == text
            ))
            .count(),
        1
    );
    let _ = render_frame(&context, &text, 3.1, vec![]);
    assert!(!egui::containers::popup::was_tooltip_open_last_frame(
        &context, target_id
    ));
}

#[test]
fn window_close_actions_remain_unchanged() {
    for width in WIDTHS {
        for (title, state, expected) in [
            ("Confirm scan", scan_state(), 0_u8),
            (
                "File no longer available",
                notice_state("File no longer available.".to_owned()),
                1_u8,
            ),
        ] {
            let context = dialog_context();
            for _ in 0..4 {
                let _ = render_dialogs(&context, &state, width, Vec::new());
            }
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new(title)))
                .expect("dialog window is registered");
            let position = egui::pos2(rect.right() - 14.0, rect.top() + 14.0);
            let _ = render_dialogs(
                &context,
                &state,
                width,
                vec![egui::Event::PointerMoved(position)],
            );
            let pointer = |pressed| egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let _ = render_dialogs(&context, &state, width, vec![pointer(true)]);
            let (_, actions) = render_dialogs(&context, &state, width, vec![pointer(false)]);
            match expected {
                0 => assert!(matches!(
                    actions.as_slice(),
                    [ApplicationAction::CancelScanPrompt]
                )),
                _ => assert!(matches!(
                    actions.as_slice(),
                    [ApplicationAction::DismissMissingFileNotice]
                )),
            }
        }
    }
}

#[test]
fn scan_popup_does_not_move_when_paths_grow_from_one_row_to_two() {
    for width in WIDTHS {
        let context = dialog_context();
        let short = progress_state(0, PathBuf::from(r"C:\a"));
        let long = progress_state(0, PathBuf::from(format!("C:\\{}", "旅行".repeat(300))));
        for _ in 0..3 {
            let _ = render_dialogs(&context, &short, width, Vec::new());
        }
        let (before, _) = render_dialogs(&context, &short, width, Vec::new());
        let before_rect = context
            .memory(|m| m.area_rect(egui::Id::new("Scanning")))
            .unwrap();
        let before_cancel = exact_text_shape(&before, "Cancel").pos;
        let (after, _) = render_dialogs(&context, &long, width, Vec::new());
        let after_rect = context
            .memory(|m| m.area_rect(egui::Id::new("Scanning")))
            .unwrap();
        let after_cancel = exact_text_shape(&after, "Cancel").pos;
        assert!(
            (before_rect.height() - after_rect.height()).abs() < 0.5,
            "popup height changed at {width}px: {before_rect:?} -> {after_rect:?}"
        );
        assert!((before_rect.top() - after_rect.top()).abs() < 0.5);
        assert!((before_cancel.y - after_cancel.y).abs() < 0.5);
    }
}

#[test]
fn long_missing_notice_keeps_dismiss_visible_and_clickable() {
    for width in WIDTHS {
        let context = dialog_context();
        let state = notice_state(format!("Missing: {}", "旅行".repeat(4000)));
        for _ in 0..4 {
            let _ = render_dialogs(&context, &state, width, Vec::new());
        }
        let (output, _) = render_dialogs(&context, &state, width, Vec::new());
        assert_window_is_inside_screen(&context, "File no longer available", width);
        assert_text_is_clipped_to_screen(&output, "Dismiss", width);
        let notice = state.missing_file_notice.as_deref().unwrap();
        let clipped = output
            .shapes
            .iter()
            .find(|clipped| matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.job.text == notice))
            .unwrap();
        let position = clipped.clip_rect.intersect(context.screen_rect()).center();
        let _ = render_dialogs_at(
            &context,
            &state,
            width,
            vec![egui::Event::PointerMoved(position)],
            2.0,
        );
        for step in 0..30 {
            let _ = render_dialogs_at(
                &context,
                &state,
                width,
                vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -1000.0),
                    modifiers: egui::Modifiers::NONE,
                }],
                2.1 + f64::from(step) * 0.1,
            );
        }
        let (scrolled, _) = render_dialogs_at(&context, &state, width, Vec::new(), 6.0);
        let clipped = scrolled
            .shapes
            .iter()
            .find(|clipped| matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.job.text == notice))
            .unwrap();
        let egui::Shape::Text(shape) = &clipped.shape else {
            unreachable!();
        };
        let last = shape
            .galley
            .rows
            .last()
            .unwrap()
            .rect
            .translate(shape.pos.to_vec2());
        assert!(clipped.clip_rect.contains_rect(last));
        let context = dialog_context();
        assert!(matches!(
            click_dialog_text(&context, &state, width, "Dismiss").as_slice(),
            [ApplicationAction::DismissMissingFileNotice]
        ));
    }
}

#[test]
fn dialog_buttons_keep_their_actions_at_each_supported_width() {
    for width in WIDTHS {
        for (text, is_expected) in [
            (
                "Full Scan (Administrator)",
                scan_action_for("Full Scan (Administrator)"),
            ),
            ("Standard Scan", scan_action_for("Standard Scan")),
            ("Cancel", scan_action_for("Cancel")),
        ] {
            let context = dialog_context();
            let state = scan_state();
            let actions = click_dialog_text(&context, &state, width, text);
            assert_eq!(actions.len(), 1, "{text} at {width}px: {actions:?}");
            assert!(is_expected(&actions[0]), "{text} at {width}px: {actions:?}");
        }

        for (text, cancel_requested) in [
            ("X", false),
            ("Cancel", false),
            ("X", true),
            ("Cancel", true),
        ] {
            let context = dialog_context();
            let mut state = progress_state(1, PathBuf::from(r"C:\Photos"));
            if let Some(ActiveJob::Scan {
                cancel_requested: current,
                ..
            }) = state.active_job.as_mut()
            {
                *current = cancel_requested;
            }
            let actions = click_dialog_text(&context, &state, width, text);
            if cancel_requested {
                assert!(actions.is_empty(), "{text} while cancelling: {actions:?}");
            } else {
                assert!(matches!(
                    actions.as_slice(),
                    [ApplicationAction::RequestCancellation]
                ));
            }
        }

        let context = dialog_context();
        let state = notice_state("File no longer available.".to_owned());
        let actions = click_dialog_text(&context, &state, width, "Dismiss");
        assert!(matches!(
            actions.as_slice(),
            [ApplicationAction::DismissMissingFileNotice]
        ));
    }
}

fn painted_button_rect(output: &egui::FullOutput, text: &str) -> egui::Rect {
    let shape = exact_text_shape(output, text);
    let text_rect = egui::Rect::from_min_size(shape.pos, shape.galley.size());
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect)
                if rect.rect.contains_rect(text_rect) && rect.rect.height() < 80.0 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or_else(|| panic!("missing button background: {text}"))
}

#[test]
fn confirmation_has_spacious_full_width_actions() {
    for width in WIDTHS {
        let context = dialog_context();
        let state = scan_state();
        for _ in 0..3 {
            let _ = render_dialogs(&context, &state, width, Vec::new());
        }
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "Confirm scan", width);
        let window = context
            .memory(|memory| memory.area_rect(egui::Id::new("Confirm scan")))
            .expect("Confirm scan window is registered");
        let prompt = exact_text_shape(&output, "Choose how to run this scan:");
        let buttons = [
            painted_button_rect(&output, "Full Scan (Administrator)"),
            painted_button_rect(&output, "Standard Scan"),
            painted_button_rect(&output, "Cancel"),
        ];
        let prompt_bottom = prompt.pos.y + prompt.galley.size().y;
        assert!(buttons[0].top() - prompt_bottom >= 16.0);
        for pair in buttons.windows(2) {
            assert!(pair[1].top() - pair[0].bottom() >= 11.0);
            assert!((pair[0].left() - pair[1].left()).abs() < 0.5);
            assert!((pair[0].right() - pair[1].right()).abs() < 0.5);
        }
        assert!(buttons[0].width() > 200.0);
        assert!(buttons[0].left() - window.left() <= 16.0);
        assert!(window.right() - buttons[0].right() <= 16.0);
    }
}

#[test]
fn scanning_progress_has_an_inset_bar_and_aligned_cancel() {
    for width in WIDTHS {
        let context = dialog_context();
        let state = progress_state(123, PathBuf::from(r"C:\Photos"));
        for _ in 0..3 {
            let _ = render_dialogs(&context, &state, width, Vec::new());
        }
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "Scanning", width);
        let window = context
            .memory(|memory| memory.area_rect(egui::Id::new("Scanning")))
            .expect("Scanning window is registered");
        let bar = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape)
                    if (shape.rect.height() - 18.0).abs() < 1.0 && shape.rect.width() > 96.0 =>
                {
                    Some(shape.rect)
                }
                _ => None,
            })
            .expect("progress bar track is painted");
        let target = exact_text_shape(&output, r"Target: C:\Photos");
        let count = exact_text_shape(&output, "123 entries/directories visited.");
        let current = exact_text_shape(&output, r"Current directory: C:\Photos");
        let cancel = painted_button_rect(&output, "Cancel");
        assert!(window.right() - bar.right() >= 16.0);
        assert!((cancel.left() - target.pos.x).abs() < 2.0);
        assert!(bar.top() > target.pos.y + target.galley.size().y);
        assert!(count.pos.y > bar.bottom());
        assert!(current.pos.y > count.pos.y + count.galley.size().y);
        assert!(cancel.top() > current.pos.y + current.galley.size().y);
        assert!(window.bottom() - cancel.bottom() >= 10.0);
    }
}
