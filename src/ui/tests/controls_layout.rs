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

#[test]
fn scan_group_width_is_measured_for_the_next_frame() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    render(&context, &state, 1280.0, vec![]);
    let width = context
        .data(|data| data.get_temp::<f32>(egui::Id::new("scan_group_natural_width")))
        .expect("the scan group stores its measured width");
    assert!(width > 0.0, "measured width was {width}");
    assert!(
        width < 200.0,
        "the scan group should measure only the Scan button, got {width}"
    );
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
