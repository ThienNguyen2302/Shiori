use super::*;
use crate::ui::controls_style;

fn render(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    let mut actions = Vec::new();
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::super::controls::draw_main(ui, state, &mut actions);
            });
        },
    );
    (output, actions)
}

fn text_positions(output: &egui::FullOutput, text: &str) -> Vec<egui::Pos2> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape.pos),
            _ => None,
        })
        .collect()
}

fn text_position(output: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
    text_positions(output, text).into_iter().next()
}

fn render_bar(context: &egui::Context, state: &ApplicationState, width: f32) -> egui::FullOutput {
    let mut actions = Vec::new();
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
                crate::theme::card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::super::controls::draw_scan_filter_bar(ui, state, &mut actions);
                });
            });
        },
    )
}

#[test]
fn filter_bar_uses_balanced_rows_on_the_first_frame() {
    let cases: &[(f32, &[&[&str]])] = &[
        (
            1280.0,
            &[&[
                "Name, extension, or path",
                "Type",
                "Drive",
                "Month",
                "Clear all filters",
            ]],
        ),
        (
            900.0,
            &[
                &["Name, extension, or path", "Type", "Drive", "Month"],
                &["Clear all filters"],
            ],
        ),
        (
            760.0,
            &[
                &["Name, extension, or path"],
                &["Type", "Drive"],
                &["Month", "Clear all filters"],
            ],
        ),
        (
            440.0,
            &[
                &["Name, extension, or path"],
                &["Type"],
                &["Drive"],
                &["Month"],
                &["Clear all filters"],
            ],
        ),
    ];
    for (width, rows) in cases {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);
        for _ in 0..2 {
            let output = render_bar(&context, &state, *width);
            let mut previous_y = None;
            for row in *rows {
                let first = text_position(&output, row[0])
                    .unwrap_or_else(|| panic!("{} missing at width {width}", row[0]));
                for label in *row {
                    let position = text_position(&output, label)
                        .unwrap_or_else(|| panic!("{label} missing at width {width}"));
                    assert!(
                        (position.y - first.y).abs() <= 4.0,
                        "{label} is not on row {} at width {width}: {position:?} vs {first:?}",
                        row[0]
                    );
                }
                if let Some(y) = previous_y {
                    assert!(first.y > y + 8.0, "rows overlap at width {width}");
                }
                previous_y = Some(first.y);
            }
        }
    }
}

fn control_rect(output: &egui::FullOutput, text: &str) -> (egui::Rect, egui::Rect) {
    let position = text_position(output, text).unwrap_or_else(|| panic!("{text} is drawn"));
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape) if shape.rect.contains(position) => {
                Some((shape.rect, clipped.clip_rect))
            }
            _ => None,
        })
        .min_by(|(a, _), (b, _)| a.area().total_cmp(&b.area()))
        .unwrap_or_else(|| panic!("control background for {text} is drawn"))
}

#[test]
fn filter_group_controls_fit_within_their_content_clip() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);
        for _ in 0..2 {
            let output = render_bar(&context, &state, width);
            for label in ["All", "All drives", "Clear all filters"] {
                let (rect, clip) = control_rect(&output, label);
                assert!(
                    rect.right() <= clip.right() + 0.5,
                    "{label} ends at {}, past content clip {} at width {width}",
                    rect.right(),
                    clip.right()
                );
            }
            let frames = input_frame_rects(&output);
            assert_eq!(frames.len(), 3, "search and month frames at width {width}");
            for frame in &frames {
                let clip = output
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        egui::Shape::Rect(shape) if shape.rect == *frame => Some(clipped.clip_rect),
                        _ => None,
                    })
                    .expect("input frame has a clip rectangle");
                assert!(frame.right() <= clip.right() + 0.5);
            }
            assert!(
                (199.0..=236.0).contains(&frames[0].width()),
                "search frame width is {} at viewport {width}",
                frames[0].width()
            );
        }
    }
}

#[test]
fn paired_filter_rows_use_aligned_equal_width_cells() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);
    let output = render_bar(&context, &state, 760.0);
    let type_label = text_position(&output, "Type").expect("Type is drawn");
    let drive_label = text_position(&output, "Drive").expect("Drive is drawn");
    let month_label = text_position(&output, "Month").expect("Month is drawn");
    let clear = text_position(&output, "Clear all filters").expect("clear action is drawn");
    assert!((type_label.x - month_label.x).abs() <= 1.0);
    assert!((type_label.y - drive_label.y).abs() <= 1.0);
    assert!(drive_label.x > type_label.x);
    assert!((month_label.y - clear.y).abs() <= 4.0);
    assert!(clear.x > month_label.x);
}

#[test]
fn stacked_filter_rows_remain_spaced_at_narrow_widths() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);
    let output = render_bar(&context, &state, 440.0);
    let frames = input_frame_rects(&output);
    let (type_control, _) = control_rect(&output, "All");
    let (drive_control, _) = control_rect(&output, "All drives");
    let (clear, _) = control_rect(&output, "Clear all filters");
    let rows = [frames[0], type_control, drive_control, frames[1], clear];
    for pair in rows.windows(2) {
        assert!(
            pair[1].top() - pair[0].bottom() >= 7.0,
            "stacked rows are too close: {:?} and {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn scan_target_and_result_folder_are_distinct_clusters_above_filters() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"C:\Scan target"));
    state.parent_filter = Some(PathBuf::from(r"C:\Results folder"));

    let (output, _) = render(&context, &state, 1280.0, vec![]);
    let scan_target = text_position(&output, "Scan target").expect("scan target label is drawn");
    let result_folder =
        text_position(&output, "Results folder").expect("result folder label is drawn");
    let scan = text_position(&output, "Scan").expect("primary scan action is drawn");
    let use_folder =
        text_position(&output, "Use selected folder").expect("folder filter action is drawn");
    let search = text_position(&output, SEARCH_PLACEHOLDER).expect("search filter is drawn");

    assert!(search.y > scan.y);
    assert!(output.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Rect(shape)
            if shape.fill == controls_style::SLATE_100
                && shape.rect.contains(scan_target)
                && shape.rect.contains(scan)
    )));
    assert!(output.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Rect(shape)
            if shape.fill == controls_style::SKY_50
                && shape.rect.contains(result_folder)
                && shape.rect.contains(use_folder)
    )));
}

#[test]
fn filter_labels_sit_left_of_their_controls() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    let (output, _) = render(&context, &state, 1280.0, vec![]);
    let type_label = text_position(&output, "Type").expect("Type label is drawn");
    let type_value = text_position(&output, "All").expect("Type selected value is drawn");
    assert!(
        type_label.x < type_value.x,
        "label {type_label:?} should be left of value {type_value:?}"
    );

    let drive_label = text_position(&output, "Drive").expect("Drive label is drawn");
    let drive_value = text_position(&output, "All drives").expect("Drive value is drawn");
    assert!(drive_label.x < drive_value.x);
}

const SEARCH_PLACEHOLDER: &str = "Name, extension, or path";

fn input_frame_rects(output: &egui::FullOutput) -> Vec<egui::Rect> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape)
                if shape.fill == controls_style::WHITE
                    && shape.stroke.color == controls_style::SLATE_300 =>
            {
                Some(shape.rect)
            }
            _ => None,
        })
        .collect()
}

fn placeholder_right_edge(output: &egui::FullOutput, text: &str) -> Option<f32> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => {
                Some(shape.pos.x + shape.galley.rect.width())
            }
            _ => None,
        })
        .next()
}

#[test]
fn search_placeholder_fits_inside_its_frame_at_each_width() {
    for width in [1280.0_f32, 900.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);

        let (output, _) = render(&context, &state, width, vec![]);
        let search_frame = input_frame_rects(&output)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("search frame is drawn at width {width}"));
        let right = placeholder_right_edge(&output, SEARCH_PLACEHOLDER)
            .unwrap_or_else(|| panic!("placeholder is drawn at width {width}"));
        assert!(
            right <= search_frame.right(),
            "placeholder ends at {right} but the search frame ends at {} (width {width})",
            search_frame.right()
        );
    }
}

#[test]
fn filter_controls_do_not_clip_at_the_right_edge() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);

        let (output, _) = render(&context, &state, width, vec![]);
        let rightmost_frame = input_frame_rects(&output)
            .iter()
            .map(|rect| rect.right())
            .fold(f32::MIN, f32::max);
        assert!(
            rightmost_frame <= width,
            "an input frame ends at {rightmost_frame}, past the window width {width}"
        );
        let clear_right = placeholder_right_edge(&output, "Clear all filters")
            .unwrap_or_else(|| panic!("Clear all filters is drawn at width {width}"));
        assert!(
            clear_right <= width,
            "Clear all filters ends at {clear_right}, past the window width {width}"
        );
    }
}

#[test]
fn search_magnifier_is_inside_left_padding_and_vertically_centered() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);
        let (output, actions) = render(&context, &state, width, vec![]);
        assert!(actions.is_empty());
        let frame = input_frame_rects(&output)[0];
        let icon = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle)
                    if circle.stroke.color == controls_style::SLATE_500
                        && (circle.radius - 14.0 * 0.32).abs() < 0.1
                        && frame.contains(circle.center) =>
                {
                    Some(circle)
                }
                _ => None,
            })
            .expect("search magnifier circle is inside the search frame");
        let slot_center_x = frame.left() + f32::from(controls_style::SEARCH_PADDING_X) + 13.0;
        assert!(
            (icon.center.x - (slot_center_x - 14.0 * 0.08)).abs() <= 2.0,
            "icon must be centered in the reserved left margin: {:?}, {frame:?}",
            icon.center
        );
        assert!(
            (icon.center.y - (frame.center().y - 14.0 * 0.08)).abs() <= 2.0,
            "icon must be vertically centered: {:?}, {frame:?}",
            icon.center
        );
        let hint = text_position(&output, SEARCH_PLACEHOLDER).expect("hint is visible");
        assert!(
            icon.center.x + icon.radius < hint.x,
            "icon must not overlap hint"
        );
    }
}

#[test]
fn target_and_folder_scope_each_show_one_path_tooltip() {
    let path = PathBuf::from(format!("C:\\Library\\{}", "long-folder".repeat(12)));
    let full = path.display().to_string();
    for target_index in 0..2 {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        context.style_mut(|style| {
            style.interaction.tooltip_delay = 0.0;
            style.interaction.show_tooltips_only_when_still = false;
        });
        let mut state = initialized_state(Mode::Media);
        state.scan_target = ScanTarget::Custom(path.clone());
        state.parent_filter = Some(path.clone());
        let (output, _) = render(&context, &state, 1280.0, vec![]);
        let mut positions: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == full => Some(shape.pos),
                _ => None,
            })
            .collect();
        positions.sort_by(|a, b| a.y.total_cmp(&b.y));
        assert_eq!(positions.len(), 2, "both inline paths must be present");
        let pos = positions[target_index] + egui::vec2(2.0, 2.0);
        let _ = render(
            &context,
            &state,
            1280.0,
            vec![egui::Event::PointerMoved(pos)],
        );
        let (output, actions) = render(&context, &state, 1280.0, vec![]);
        assert!(actions.is_empty());
        let tooltip_count = output
            .shapes
            .iter()
            .filter(|clipped| {
                matches!(
                    &clipped.shape,
                    egui::Shape::Text(shape)
                        if shape.galley.job.text == full && !shape.galley.elided
                )
            })
            .count();
        assert_eq!(
            tooltip_count, 1,
            "chip {target_index} must show one tooltip"
        );
    }
}
