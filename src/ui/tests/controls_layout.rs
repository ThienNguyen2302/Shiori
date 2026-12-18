use super::*;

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
fn target_chip_is_shown_only_at_768_and_wider() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"C:\Photos\Summer"));

    // The first frame stores the measured scan group width for the next frame.
    render(&context, &state, 1280.0, vec![]);
    let (wide, _) = render(&context, &state, 1280.0, vec![]);
    let (narrow, _) = render(&context, &state, 440.0, vec![]);

    assert_eq!(text_positions(&wide, r"C:\Photos\Summer").len(), 1);
    assert_eq!(text_positions(&narrow, r"C:\Photos\Summer").len(), 0);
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
}
