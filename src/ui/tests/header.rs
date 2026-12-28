use super::*;

fn render(
    context: &egui::Context,
    state: &ApplicationState,
    started: bool,
    width: f32,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    let mut actions = Vec::new();
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 300.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::super::draw_top_bar(ui, state, started, &mut actions);
            });
        },
    );
    (output, actions)
}

fn text_position(output: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape.pos),
            _ => None,
        })
}

#[test]
fn header_shows_target_and_hides_caption_at_narrow_width() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    let (wide, _) = render(&context, &state, true, 1280.0, vec![]);
    assert!(text_position(&wide, "Active scan target:").is_some());
    assert!(text_position(&wide, "All available drives").is_some());
    assert!(wide.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Rect(rect) if rect.fill == crate::theme::ACCENT
    )));
    let wide_controls = text_position(&wide, "Docs").unwrap();
    let wide_target = text_position(&wide, "All available drives").unwrap();
    assert!(
        (wide_controls.y - wide_target.y).abs() < 12.0,
        "wide controls at {wide_controls:?}, target at {wide_target:?}"
    );

    let (narrow, _) = render(&context, &state, true, 440.0, vec![]);
    assert!(text_position(&narrow, "Active scan target:").is_none());
    assert!(text_position(&narrow, "All available drives").is_some());
    let narrow_controls = text_position(&narrow, "Docs").unwrap();
    let narrow_target = text_position(&narrow, "All available drives").unwrap();
    assert!((narrow_target.y - narrow_controls.y).abs() < 12.0);

    let (failed, _) = render(&context, &state, false, 1280.0, vec![]);
    assert!(text_position(&failed, "Active scan target:").is_none());
    assert!(text_position(&failed, "All available drives").is_none());
}

#[test]
fn duplicate_branding_spacing_is_removed_without_changing_widget_order() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    let (output, _) = render(&context, &state, true, 1280.0, vec![]);
    let docs = text_position(&output, "Docs").expect("mode control remains visible");
    let target =
        text_position(&output, "All available drives").expect("scan target remains visible");
    assert!(docs.x < 188.71875);
    assert!(target.x < 465.65625);

    assert!(!output.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Text(shape) if shape.galley.job.text == "Shiori"
    )));
    assert!(!output.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Rect(rect)
            if rect.fill == egui::Color32::from_rgb(15, 23, 42)
    )));
}

#[test]
fn header_shortens_long_unicode_target_without_changing_state() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state(Mode::Media);
    let path = PathBuf::from(format!("C:\\{}\\終端.jpg", "長".repeat(40)));
    state.scan_target = ScanTarget::Custom(path.clone());
    let shortened = format!("C:\\{}…{}\\終端.jpg", "長".repeat(13), "長".repeat(9));

    let (output, _) = render(&context, &state, true, 1280.0, vec![]);
    assert!(text_position(&output, &shortened).is_some());
    assert_eq!(state.scan_target, ScanTarget::Custom(path));
}

#[test]
fn shortened_header_target_shows_only_one_full_tooltip() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    context.style_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    let mut state = initialized_state(Mode::Media);
    let path = PathBuf::from(format!("C:\\{}\\終端.jpg", "長".repeat(80)));
    let full = path.display().to_string();
    state.scan_target = ScanTarget::Custom(path);
    let (output, _) = render(&context, &state, true, 1280.0, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.contains('…') => {
                Some(shape.pos + egui::vec2(2.0, 2.0))
            }
            _ => None,
        })
        .expect("shortened target is visible");
    let _ = render(
        &context,
        &state,
        true,
        1280.0,
        vec![egui::Event::PointerMoved(pos)],
    );
    let (output, actions) = render(&context, &state, true, 1280.0, vec![]);
    assert!(actions.is_empty());
    let count = output
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Text(shape) if shape.galley.job.text == full && !shape.galley.elided
            )
        })
        .count();
    assert_eq!(count, 1);
}

#[test]
fn header_mode_click_dispatches_only_when_enabled() {
    for disabled in [false, true] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state(Mode::Media);
        state.scan_start_pending = disabled;
        let (output, _) = render(&context, &state, true, 1280.0, vec![]);
        let docs = text_position(&output, "Docs").expect("Docs is visible") + egui::vec2(4.0, 4.0);
        let _ = render(
            &context,
            &state,
            true,
            1280.0,
            vec![egui::Event::PointerMoved(docs)],
        );
        let pointer = |pressed| egui::Event::PointerButton {
            pos: docs,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = render(&context, &state, true, 1280.0, vec![pointer(true)]);
        let (_, actions) = render(&context, &state, true, 1280.0, vec![pointer(false)]);
        if disabled {
            assert!(actions.is_empty());
        } else {
            assert!(matches!(
                actions.as_slice(),
                [ApplicationAction::SwitchMode(Mode::Docs)]
            ));
        }
    }
}
