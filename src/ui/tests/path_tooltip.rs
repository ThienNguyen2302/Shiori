use super::*;

fn long_state(view: ResultsView, repeats: usize) -> ApplicationState {
    let mut state = initialized_state();
    let parent = PathBuf::from(format!("C:\\Library\\{}", "旅行é".repeat(repeats)));
    let full_path = parent.join(format!("{}.jpg", "猫é".repeat(repeats)));
    let mut file = state.results[0].clone();
    file.file_name = full_path.file_name().unwrap().to_os_string();
    file.parent_folder = parent.clone();
    file.full_path = full_path;
    state.results = vec![file.clone()];
    state.selection = None;
    state.total_results = 1;
    state.results_view = view;
    state.load_folder_summaries(
        parent
            .ancestors()
            .filter(|path| !path.as_os_str().is_empty())
            .map(|path| FolderSummary {
                path: path.to_path_buf(),
                path_key: path_key(path),
                matching_files: u64::from(path == parent),
            })
            .collect(),
    );
    state.expand_ancestors_for_paths(std::slice::from_ref(&parent));
    state.store_folder_child_page(
        &parent,
        0,
        QueryPage {
            entries: vec![file],
            total: 1,
        },
    );
    state
}

fn hovered(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    target: &str,
) -> (egui::FullOutput, egui::Pos2) {
    let (output, _) = render_at_time(context, state, width, Vec::new(), Some(1.0));
    let shape = text_shape_with_fragment(&output, target);
    let position = shape.pos + egui::vec2(4.0, 4.0);
    let (_, actions) = render_at_time(
        context,
        state,
        width,
        vec![egui::Event::PointerMoved(position)],
        Some(2.0),
    );
    assert!(actions.is_empty());
    let (output, actions) = render_at_time(context, state, width, Vec::new(), Some(3.0));
    assert!(actions.is_empty());
    (output, position)
}

fn tooltip<'a>(output: &'a egui::FullOutput, text: &str) -> &'a egui::epaint::ClippedShape {
    output
        .shapes
        .iter()
        .rev()
        .find(|clipped| {
            matches!(
                &clipped.shape, egui::Shape::Text(shape) if shape.galley.job.text == text
            )
        })
        .unwrap_or_else(|| panic!("missing complete tooltip {text:?}"))
}

fn assert_tooltip_bounds(output: &egui::FullOutput, text: &str, width: f32) {
    let clipped = tooltip(output, text);
    let egui::Shape::Text(shape) = &clipped.shape else {
        unreachable!()
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
    assert!(!shape.galley.elided);
    for row in &shape.galley.rows {
        let rect = row.rect.translate(shape.pos.to_vec2());
        if clipped.clip_rect.intersects(rect) {
            assert!(rect.left() >= clipped.clip_rect.left() - 0.5);
            assert!(rect.right() <= clipped.clip_rect.right() + 0.5);
            assert!(rect.left() >= screen.left() - 0.5);
            assert!(rect.right() <= screen.right() + 0.5);
        }
    }
    assert!(
        output
            .shapes
            .iter()
            .any(|candidate| match &candidate.shape {
                egui::Shape::Rect(frame) => {
                    screen.contains_rect(frame.rect)
                        && frame.rect.contains(shape.pos)
                        && frame.rect.width() >= shape.galley.rect.width()
                }
                _ => false,
            }),
        "tooltip frame must fit the screen"
    );
}

#[test]
fn path_tooltip_shows_complete_paths_and_breadcrumbs_in_both_views() {
    for width in [1280.0, 900.0, 760.0, 440.0] {
        for view in [ResultsView::FolderTree, ResultsView::FlatList] {
            let state = long_state(view, 60);
            let file = &state.results[0];
            let name = file.file_name.to_string_lossy().into_owned();
            let full = file.full_path.display().to_string();
            let folder = file.parent_folder.display().to_string();
            let component = file.parent_folder.file_name().unwrap().to_string_lossy();
            let context = egui::Context::default();
            crate::theme::apply(&context);
            let (output, _) = hovered(&context, &state, width, &name);
            assert_tooltip_bounds(&output, &full, width);

            if width >= 740.0 {
                let context = egui::Context::default();
                crate::theme::apply(&context);
                let (output, _) = hovered(&context, &state, width, "Image (JPG)");
                assert_tooltip_bounds(&output, &full, width);
            }

            if view == ResultsView::FolderTree || width >= 780.0 {
                let context = egui::Context::default();
                crate::theme::apply(&context);
                let target = if view == ResultsView::FolderTree {
                    component.as_ref()
                } else {
                    &folder
                };
                let expected = if view == ResultsView::FolderTree {
                    super::super::folder_path_breadcrumb(&file.parent_folder)
                } else {
                    folder.clone()
                };
                let (output, _) = hovered(&context, &state, width, target);
                assert_tooltip_bounds(&output, &expected, width);
            }
        }
    }
}

#[test]
fn truncated_folder_cell_has_only_one_full_path_tooltip() {
    let width = 900.0;
    let state = long_state(ResultsView::FlatList, 60);
    let folder = state.results[0].parent_folder.display().to_string();
    let context = egui::Context::default();
    crate::theme::apply(&context);

    let (output, _) = hovered(&context, &state, width, &folder);
    let tooltip_shapes = output
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Text(shape)
                    if shape.galley.job.text == folder && !shape.galley.elided
            )
        })
        .count();
    assert_eq!(
        tooltip_shapes, 1,
        "there must be exactly one full-path tooltip"
    );
    assert_tooltip_bounds(&output, &folder, width);
}

#[test]
fn path_tooltip_stays_on_screen_near_right_edge() {
    let width = 440.0;
    let state = long_state(ResultsView::FlatList, 60);
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let (output, _) = render_at_time(&context, &state, width, Vec::new(), Some(1.0));
    let name = state.results[0].file_name.to_string_lossy();
    let shape = text_shape_with_fragment(&output, &name);
    let point = egui::pos2(width - 28.0, shape.pos.y + 4.0);
    let _ = render_at_time(
        &context,
        &state,
        width,
        vec![egui::Event::PointerMoved(point)],
        Some(2.0),
    );
    let (output, actions) = render_at_time(&context, &state, width, Vec::new(), Some(3.0));
    assert!(actions.is_empty());
    assert_tooltip_bounds(
        &output,
        &state.results[0].full_path.display().to_string(),
        width,
    );
}

#[test]
fn path_tooltip_tree_folder_still_selects_its_full_path() {
    let state = long_state(ResultsView::FolderTree, 60);
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let parent = &state.results[0].parent_folder;
    let component = parent.file_name().unwrap().to_string_lossy();
    let (_, pos) = hovered(&context, &state, 900.0, &component);
    let event = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = render_at_time(&context, &state, 900.0, vec![event(true)], Some(4.0));
    let (_, actions) = render_at_time(&context, &state, 900.0, vec![event(false)], Some(4.1));
    assert!(actions.iter().any(
        |action| matches!(action, ApplicationAction::SelectTreeFolder(path) if path == parent)
    ));
}

#[test]
fn path_tooltip_tall_content_scrolls_with_pointer_over_popup() {
    let width = 440.0;
    let state = long_state(ResultsView::FlatList, 1200);
    let file = &state.results[0];
    let full = file.full_path.display().to_string();
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let (output, _) = hovered(&context, &state, width, &file.file_name.to_string_lossy());
    let full_shapes = output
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
    assert_eq!(full_shapes, 1, "tall hover must show one complete path");
    let clipped = tooltip(&output, &full);
    let egui::Shape::Text(shape) = &clipped.shape else {
        unreachable!()
    };
    let initial_y = shape.pos.y;
    let point = clipped.clip_rect.intersect(context.screen_rect()).center();
    let _ = render_at_time(
        &context,
        &state,
        width,
        vec![egui::Event::PointerMoved(point)],
        Some(3.1),
    );
    for step in 0..30 {
        let _ = render_at_time(
            &context,
            &state,
            width,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -1000.0),
                modifiers: egui::Modifiers::NONE,
            }],
            Some(3.2 + f64::from(step) * 0.1),
        );
    }
    let (output, actions) = render_at_time(&context, &state, width, Vec::new(), Some(7.0));
    assert!(actions.is_empty());
    let clipped = tooltip(&output, &full);
    let egui::Shape::Text(shape) = &clipped.shape else {
        unreachable!()
    };
    assert!(shape.pos.y < initial_y);
    let last = shape
        .galley
        .rows
        .last()
        .unwrap()
        .rect
        .translate(shape.pos.to_vec2());
    assert!(
        clipped.clip_rect.contains_rect(last),
        "last row must be visible after scrolling"
    );

    let _ = render_at_time(
        &context,
        &state,
        width,
        vec![egui::Event::PointerMoved(egui::pos2(1.0, 1.0))],
        Some(7.1),
    );
    let (output, actions) = render_at_time(&context, &state, width, Vec::new(), Some(8.0));
    assert!(actions.is_empty());
    assert!(!output.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Text(shape) if shape.galley.job.text == full && !shape.galley.elided
    )));
}

#[test]
fn path_tooltip_file_clicks_and_context_menu_keep_actions() {
    for view in [ResultsView::FolderTree, ResultsView::FlatList] {
        let state = long_state(view, 60);
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let name = state.results[0].file_name.to_string_lossy();
        let (_, pos) = hovered(&context, &state, 900.0, &name);
        let event = |button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = render_at_time(
            &context,
            &state,
            900.0,
            vec![event(egui::PointerButton::Primary, true)],
            Some(4.0),
        );
        let (_, actions) = render_at_time(
            &context,
            &state,
            900.0,
            vec![event(egui::PointerButton::Primary, false)],
            Some(4.1),
        );
        assert!(actions.iter().any(|action| matches!(action, ApplicationAction::SelectResult(path) if path == &state.results[0].full_path)));
        let _ = render_at_time(
            &context,
            &state,
            900.0,
            vec![event(egui::PointerButton::Primary, true)],
            Some(4.2),
        );
        let (_, actions) = render_at_time(
            &context,
            &state,
            900.0,
            vec![event(egui::PointerButton::Primary, false)],
            Some(4.3),
        );
        assert!(actions
            .iter()
            .any(|action| matches!(action, ApplicationAction::OpenSelectedFile)));
        let _ = render_at_time(
            &context,
            &state,
            900.0,
            vec![event(egui::PointerButton::Secondary, true)],
            Some(5.0),
        );
        let (_, actions) = render_at_time(
            &context,
            &state,
            900.0,
            vec![event(egui::PointerButton::Secondary, false)],
            Some(5.1),
        );
        assert!(actions
            .iter()
            .any(|action| matches!(action, ApplicationAction::SelectResult(_))));
        let (output, _) = render_at_time(&context, &state, 900.0, Vec::new(), Some(5.2));
        assert!(
            !text_positions(&output, "Open with…").is_empty(),
            "context menu missing in {view:?}"
        );
    }
}
