use super::*;
use crate::index::{FolderSummary, QueryPage};
use crate::paths::path_key;
use crate::scanner::{Category, Mode};
use std::path::PathBuf;

#[path = "path_tooltip.rs"]
mod path_tooltip_tests;

fn entry(name: &str, size_bytes: u64) -> Entry {
    let full_path = PathBuf::from(format!(
        r"C:\Library\deeply-nested-folder-name-that-must-truncate-cleanly\{name}"
    ));
    Entry {
        file_name: full_path.file_name().unwrap().to_os_string(),
        extension: full_path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        parent_folder: full_path.parent().unwrap().to_path_buf(),
        drive: PathBuf::from(r"C:\"),
        size_bytes,
        modified_timestamp: 1_700_000_000,
        category: Category::Image,
        mode: Mode::Media,
        full_path,
    }
}

fn initialized_state() -> ApplicationState {
    let long = entry(
        "very-long-file-name-that-must-truncate-cleanly-without-moving-neighboring-columns.jpg",
        42,
    );
    let short = entry("small.jpg", 7);
    let folder = long.parent_folder.clone();
    let mut state = ApplicationState::new(
        true,
        vec![PathBuf::from(r"C:\")],
        vec![PathBuf::from(r"C:\")],
        [true, false],
    );
    state.results = vec![long.clone(), short.clone()];
    state.total_results = state.results.len() as u64;
    state.selection = Some(long.clone());
    state.folder_summaries = folder
        .ancestors()
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| FolderSummary {
            path: path.to_path_buf(),
            path_key: path_key(path),
            matching_files: if path == folder { 2 } else { 0 },
        })
        .collect();
    state.expand_ancestors_for_paths(std::slice::from_ref(&folder));
    state.store_folder_child_page(
        &folder,
        0,
        QueryPage {
            entries: vec![long, short],
            total: 2,
        },
    );
    state
}

fn render(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    render_at_time(context, state, width, events, None)
}

fn render_at_time(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    events: Vec<egui::Event>,
    time: Option<f64>,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    let mut actions = Vec::new();
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            time,
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::draw_results_toolbar(ui, state, &mut actions);
                ui.separator();
                super::draw_results(ui, state, &mut actions);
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

fn text_position(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
    text_positions(output, text)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{text} is drawn"))
}

fn text_right(output: &egui::FullOutput, text: &str) -> f32 {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => {
                Some(shape.pos.x + shape.galley.rect.width())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{text} is drawn"))
}

fn text_shape_with_fragment<'a>(
    output: &'a egui::FullOutput,
    fragment: &str,
) -> &'a egui::epaint::TextShape {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text.contains(fragment) => Some(shape),
            _ => None,
        })
        .unwrap_or_else(|| panic!("text containing {fragment:?} is drawn"))
}

fn header_position(output: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
    let header_y = text_position(output, "Name").y;
    text_positions(output, text)
        .into_iter()
        .find(|position| (position.y - header_y).abs() <= 1.0)
}

fn has_rect_fill_at(output: &egui::FullOutput, position: egui::Pos2, fill: egui::Color32) -> bool {
    output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Rect(shape) => shape.fill == fill && shape.rect.contains(position),
        _ => false,
    })
}

fn click_text(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
    text: &str,
) -> Vec<ApplicationAction> {
    let (output, _) = render(context, state, width, Vec::new());
    let position = text_position(&output, text) + egui::vec2(4.0, 4.0);
    let _ = render(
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
    let _ = render(context, state, width, vec![pointer(true)]);
    let (_, actions) = render(context, state, width, vec![pointer(false)]);
    actions
}

#[test]
fn folder_tree_hierarchy_is_nested_left_aligned_and_clipped_to_name_cells() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state();
        state.results_view = ResultsView::FolderTree;
        let (output, _) = render(&context, &state, width, Vec::new());

        assert!(
            !text_positions(&output, r"C:\").is_empty(),
            "drive root must be a separate folder row at {width}px"
        );
        assert!(
            !text_positions(&output, "Library").is_empty(),
            "the child folder must be a separate folder row at {width}px"
        );
        let folder_name = "deeply-nested-folder-name-that-must-truncate-cleanly";
        let folder_shape = text_shape_with_fragment(&output, folder_name);
        let count_shape = text_shape_with_fragment(&output, "2 matching file(s)");
        let caret_shape = text_positions(&output, "v")
            .into_iter()
            .find(|position| (position.y - folder_shape.pos.y).abs() <= 1.0)
            .expect("expanded folder caret is drawn");

        assert!(
            caret_shape.x < folder_shape.pos.x,
            "folder label must follow its caret at {width}px"
        );
        assert!(
            folder_shape.pos.x < count_shape.pos.x,
            "folder label must remain left of the count at {width}px"
        );
        assert!(
            text_right(&output, "2 matching file(s)") > folder_shape.pos.x,
            "folder count must remain right-aligned at {width}px"
        );

        for clipped in &output.shapes {
            if let egui::Shape::Text(shape) = &clipped.shape {
                let right = shape.pos.x + shape.galley.rect.width();
                assert!(
                    right <= clipped.clip_rect.right() + 0.5,
                    "text ends at {right}, past its clip {} at {width}px",
                    clipped.clip_rect.right()
                );
            }
        }

        let file_name = state.results[0].file_name.to_string_lossy();
        let file_shape = text_shape_with_fragment(&output, file_name.as_ref());
        let file_marker = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle)
                    if (circle.center.y
                        - (file_shape.pos.y + file_shape.galley.rect.height() * 0.5))
                        .abs()
                        <= 1.0 =>
                {
                    Some(circle.center)
                }
                _ => None,
            })
            .next()
            .expect("file marker is drawn");
        assert!(
            file_marker.x < file_shape.pos.x,
            "file label must follow its marker at {width}px"
        );
    }

    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.results_view = ResultsView::FolderTree;
    let (output, _) = render_at_time(&context, &state, 1280.0, Vec::new(), Some(1.0));
    let folder_shape = text_shape_with_fragment(&output, "deeply-nested-folder-name");
    let folder_position = folder_shape.pos + egui::vec2(4.0, 4.0);
    let _ = render_at_time(
        &context,
        &state,
        1280.0,
        vec![egui::Event::PointerMoved(folder_position)],
        Some(2.0),
    );
    let (tooltip_output, _) = render_at_time(&context, &state, 1280.0, Vec::new(), Some(3.0));
    let tooltip = super::folder_path_breadcrumb(&state.results[0].parent_folder);
    assert!(
        !text_positions(&tooltip_output, &tooltip).is_empty(),
        "folder tooltip should show the full chain formatted with breadcrumb separators"
    );
}

#[test]
fn result_headers_follow_prototype_breakpoints() {
    let cases: &[(f32, &[&str], &[&str])] = &[
        (
            1280.0,
            &["Name", "Size", "Modified", "Type"],
            &["Name", "Folder", "Size", "Modified", "Type"],
        ),
        (
            900.0,
            &["Name", "Size", "Type"],
            &["Name", "Folder", "Size", "Type"],
        ),
        (760.0, &["Name", "Type"], &["Name", "Type"]),
        (440.0, &["Name"], &["Name"]),
    ];

    for (width, tree_headers, flat_headers) in cases {
        for (view, expected_headers) in [
            (ResultsView::FolderTree, *tree_headers),
            (ResultsView::FlatList, *flat_headers),
        ] {
            let context = egui::Context::default();
            crate::theme::apply(&context);
            let mut state = initialized_state();
            state.results_view = view;
            let (output, _) = render(&context, &state, *width, Vec::new());

            for header in ["Name", "Folder", "Size", "Modified", "Type"] {
                assert_eq!(
                    header_position(&output, header).is_some(),
                    expected_headers.contains(&header),
                    "unexpected visibility of {header} in {view:?} at {width}px"
                );
            }

            let header_positions: Vec<_> = expected_headers
                .iter()
                .map(|header| header_position(&output, header).unwrap())
                .collect();
            for pair in header_positions.windows(2) {
                assert!(
                    pair[0].x < pair[1].x,
                    "headers are out of order in {view:?} at {width}px: {pair:?}"
                );
            }
        }
    }
}

#[test]
fn result_text_stays_inside_its_clip_and_rows_keep_alignment() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        for view in [ResultsView::FolderTree, ResultsView::FlatList] {
            let context = egui::Context::default();
            crate::theme::apply(&context);
            let mut state = initialized_state();
            state.results_view = view;
            let (output, _) = render(&context, &state, width, Vec::new());

            for clipped in &output.shapes {
                if let egui::Shape::Text(shape) = &clipped.shape {
                    let right = shape.pos.x + shape.galley.rect.width();
                    assert!(
                        right <= clipped.clip_rect.right() + 0.5,
                        "text ends at {right}, past clip {} at {width}px in {view:?}",
                        clipped.clip_rect.right()
                    );
                }
            }

            if view == ResultsView::FlatList && width >= 780.0 {
                let folder_header = header_position(&output, "Folder").unwrap();
                let folder_text = state.results[0].parent_folder.display().to_string();
                let folder_value = text_position(&output, &folder_text);
                assert!(
                    (folder_header.x - folder_value.x).abs() <= 1.0,
                    "Folder header and cell are misaligned at {width}px"
                );
                let next_header = if width >= 820.0 { "Size" } else { "Type" };
                assert!(
                    text_right(&output, &folder_text)
                        <= header_position(&output, next_header).unwrap().x,
                    "Folder text overlaps the next column at {width}px"
                );
            }
            if view == ResultsView::FolderTree {
                let count = text_position(&output, "2 matching file(s)");
                if let Some(type_header) = header_position(&output, "Type") {
                    let folder_type = text_positions(&output, "Folder")
                        .into_iter()
                        .find(|position| position.y > type_header.y)
                        .expect("folder type marker is drawn under the header");
                    assert!(
                        (type_header.x - folder_type.x).abs() <= 1.0,
                        "Folder Tree type marker is misaligned at {width}px"
                    );
                }
                let name_boundary = if width >= 820.0 {
                    header_position(&output, "Size")
                } else if width >= 740.0 {
                    header_position(&output, "Type")
                } else {
                    None
                };
                if let Some(boundary) = name_boundary {
                    assert!(
                        text_right(&output, "2 matching file(s)") <= boundary.x,
                        "folder summary overlaps metadata at {width}px"
                    );
                }
                assert!(count.y > header_position(&output, "Name").unwrap().y);
            }

            let filename = state.results[0].file_name.to_string_lossy();
            let name_boundary = if view == ResultsView::FlatList && width >= 780.0 {
                header_position(&output, "Folder")
            } else if width >= 820.0 {
                header_position(&output, "Size")
            } else if width >= 740.0 {
                header_position(&output, "Type")
            } else {
                None
            };
            if let Some(boundary) = name_boundary {
                assert!(
                    text_right(&output, filename.as_ref()) <= boundary.x,
                    "file name overlaps the next column at {width}px in {view:?}"
                );
            }

            for (header, value) in [
                (
                    "Size",
                    crate::format::format_size(state.results[0].size_bytes),
                ),
                (
                    "Modified",
                    crate::format::format_modified(state.results[0].modified_timestamp).unwrap(),
                ),
                ("Type", "Image (JPG)".to_owned()),
            ] {
                if let Some(header_position) = header_position(&output, header) {
                    let value_position = text_position(&output, &value);
                    assert!(
                        (header_position.x - value_position.x).abs() <= 1.0,
                        "{header} header and cell are misaligned at {width}px in {view:?}"
                    );
                }
            }

            let long_name = state.results[0].file_name.to_string_lossy();
            let first_row = text_position(&output, long_name.as_ref());
            let second_row = text_position(&output, "small.jpg");
            let row_gap = second_row.y - first_row.y;
            assert!(
                (24.0..=40.0).contains(&row_gap),
                "row spacing is {row_gap}px at {width}px in {view:?}"
            );
        }
    }
}

#[test]
fn toolbar_pagination_is_only_available_in_flat_list() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state();
        state.total_results = u64::from(crate::ui::PAGE_SIZE) * 3;
        state.page_index = 1;
        state.results_view = ResultsView::FolderTree;
        let (output, actions) = render(&context, &state, width, Vec::new());
        for label in ["Previous", "Next", super::page_summary(&state).as_str()] {
            assert!(
                text_positions(&output, label).is_empty(),
                "{label} must be hidden in Folder Tree at {width}px"
            );
        }
        assert!(actions.is_empty());

        state.results_view = ResultsView::FlatList;
        let (output, _) = render(&context, &state, width, Vec::new());
        if width == 1280.0 {
            assert!(
                text_position(&output, "Folder Tree").x < text_position(&output, "Open").x,
                "view toggle stays left of contextual actions"
            );
        }
        for label in ["Previous", "Next", super::page_summary(&state).as_str()] {
            assert_eq!(text_positions(&output, label).len(), 1);
            assert!(
                text_position(&output, label).x >= 0.0 && text_right(&output, label) <= width,
                "{label} must fit in Flat List at {width}px"
            );
        }
        assert!(matches!(
            click_text(&context, &state, width, "Previous").as_slice(),
            [ApplicationAction::PreviousPage]
        ));
        assert!(matches!(
            click_text(&context, &state, width, "Next").as_slice(),
            [ApplicationAction::NextPage]
        ));

        state.page_index = 0;
        assert!(click_text(&context, &state, width, "Previous").is_empty());
        state.page_index = state.last_page_index();
        assert!(click_text(&context, &state, width, "Next").is_empty());
    }
}

#[test]
fn toolbar_actions_dispatch_only_when_enabled() {
    let cases = [
        ("Open", 0),
        ("Open containing folder", 1),
        ("Rescan selected folder", 2),
    ];

    for (label, action) in cases {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state();
        let actions = click_text(&context, &state, 1280.0, label);
        match action {
            0 => assert!(
                matches!(actions.as_slice(), [ApplicationAction::OpenSelectedFile]),
                "{label} dispatched {actions:?}"
            ),
            1 => assert!(
                matches!(actions.as_slice(), [ApplicationAction::OpenSelectedFolder]),
                "{label} dispatched {actions:?}"
            ),
            _ => assert!(
                matches!(actions.as_slice(), [ApplicationAction::RequestFolderRescan]),
                "{label} dispatched {actions:?}"
            ),
        }
    }

    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.selection = None;
    assert!(click_text(&context, &state, 1280.0, "Open").is_empty());

    state.selection = Some(state.results[0].clone());
    state.scan_start_pending = true;
    assert!(click_text(&context, &state, 1280.0, "Open").is_empty());

    state.scan_start_pending = false;
    state.pending_scan_target = Some(crate::scan_target::ScanTarget::All);
    assert!(click_text(&context, &state, 1280.0, "Rescan selected folder").is_empty());
}

#[test]
fn folder_tree_selection_enables_folder_actions() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.results_view = ResultsView::FolderTree;
    state.selection = None;
    state.parent_filter = Some(PathBuf::from(r"C:\Library\selected"));

    assert!(matches!(
        click_text(&context, &state, 1280.0, "Open selected folder").as_slice(),
        [ApplicationAction::OpenFilterFolder]
    ));
    assert!(matches!(
        click_text(&context, &state, 1280.0, "Rescan selected folder").as_slice(),
        [ApplicationAction::RequestFolderRescan]
    ));
}

#[test]
fn toolbar_explains_when_no_result_item_is_selected() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.selection = None;
    state.parent_filter = None;

    let (output, _) = render(&context, &state, 1280.0, Vec::new());
    assert_eq!(
        text_positions(&output, "Select a file or folder to enable actions.").len(),
        1
    );
    for label in ["Open", "Open containing folder", "Rescan selected folder"] {
        assert!(click_text(&context, &state, 1280.0, label).is_empty());
    }
}

#[test]
fn selected_zebra_and_hover_fills_cover_their_rows() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.results_view = ResultsView::FlatList;
    let (output, _) = render(&context, &state, 1280.0, Vec::new());
    let selected = text_position(
        &output,
        state.results[0].file_name.to_string_lossy().as_ref(),
    );
    let striped = text_position(&output, "small.jpg");
    let selected_fill = egui::Color32::from_rgb(224, 242, 254);
    let stripe_fill = egui::Color32::from_rgb(248, 250, 252);
    let hover_fill = egui::Color32::from_rgb(241, 245, 249);

    assert!(has_rect_fill_at(&output, selected, selected_fill));
    assert!(has_rect_fill_at(&output, striped, stripe_fill));

    let (hovered_output, _) = render(
        &context,
        &state,
        1280.0,
        vec![egui::Event::PointerMoved(striped + egui::vec2(4.0, 4.0))],
    );
    assert!(has_rect_fill_at(&hovered_output, striped, hover_fill));
}

#[test]
fn folder_tree_short_names_align_left_and_guides_use_actual_marker_bounds() {
    let names = ["README.md", "SKILL.md", "url-reference.md"];

    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state();
        state.results_view = ResultsView::FolderTree;

        let entries: Vec<Entry> = names.iter().map(|name| entry(name, 7)).collect();
        state.results = entries.clone();
        state.total_results = entries.len() as u64;
        state.selection = None;
        let folder = entries[0].parent_folder.clone();
        for summary in &mut state.folder_summaries {
            if summary.path == folder {
                summary.matching_files = entries.len() as u64;
            }
        }
        state.store_folder_child_page(
            &folder,
            0,
            QueryPage {
                entries: entries.clone(),
                total: entries.len() as u64,
            },
        );

        let (output, _) = render(&context, &state, width, Vec::new());
        let mut name_x_positions = Vec::new();
        let guide_color = egui::Color32::from_rgb(148, 163, 184);

        for (index, name) in names.into_iter().enumerate() {
            let name_shape = text_shape_with_fragment(&output, name);
            let name_y = name_shape.pos.y + name_shape.galley.rect.height() * 0.5;
            let marker = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Circle(circle) if (circle.center.y - name_y).abs() <= 1.0 => {
                        Some(circle)
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("{name} marker is drawn at {width}px"));
            let gap = name_shape.pos.x - marker.center.x - marker.radius;

            assert!(
                (6.0..=32.0).contains(&gap),
                "{name} has text-to-dot gap {gap}px at {width}px"
            );
            let fill = if index % 2 == 1 {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_rgb(248, 250, 252)
            };
            assert!(has_rect_fill_at(&output, name_shape.pos, fill));
            name_x_positions.push(name_shape.pos.x);

            let horizontal_tick = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == guide_color
                            && (points[0].y - name_y).abs() <= 1.0
                            && points[0].y == points[1].y =>
                    {
                        Some(points[1].x)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name} horizontal guide tick is drawn"));
            assert!(
                horizontal_tick < marker.center.x - marker.radius,
                "horizontal tick ends at {horizontal_tick}, not before dot bounds at {width}px"
            );
        }

        let first = name_x_positions[0];
        assert!(
            name_x_positions
                .iter()
                .all(|position| (*position - first).abs() <= 1.0),
            "sibling file names are misaligned at {width}px: {name_x_positions:?}"
        );
        let caret_x = |folder_name: &str| {
            let folder = text_shape_with_fragment(&output, folder_name);
            text_positions(&output, "v")
                .into_iter()
                .find(|position| (position.y - folder.pos.y).abs() <= 1.0)
                .expect("folder caret is drawn")
                .x
        };
        let root_x = caret_x(r"C:\");
        let child_x = caret_x("Library");
        let grandchild_x = caret_x("deeply-nested-folder-name");
        assert!((child_x - root_x - 20.0).abs() <= 1.0);
        assert!((grandchild_x - child_x - 20.0).abs() <= 1.0);

        let guide_lines: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == guide_color && stroke.width == 1.0 =>
                {
                    Some(*points)
                }

                _ => None,
            })
            .collect();
        assert!(
            !guide_lines.is_empty(),
            "paint-only tree guides must be drawn at {width}px"
        );
        let mut vertical_lines: Vec<_> = guide_lines
            .iter()
            .filter(|points| (points[0].y - points[1].y).abs() > 1.0)
            .map(|points| points[0].x)
            .collect();
        vertical_lines.sort_by(|a, b| a.total_cmp(b));
        vertical_lines.dedup_by(|a, b| (*a - *b).abs() <= 0.5);
        assert!(
            vertical_lines.windows(2).any(|pair| {
                (pair[1] - pair[0]).abs() >= 19.5 && (pair[1] - pair[0]).abs() <= 20.5
            }),
            "20 px guide indentation is missing at {width}px: {vertical_lines:?}"
        );
        for clipped in &output.shapes {
            if let egui::Shape::LineSegment { points, stroke } = &clipped.shape {
                if stroke.color == guide_color {
                    assert!(
                        points
                            .iter()
                            .all(|point| clipped.clip_rect.contains(*point)),
                        "guide {points:?} extends outside clip {:?} at {width}px",
                        clipped.clip_rect
                    );
                }
            }
        }
    }
}

#[test]
fn folder_tree_capped_depth_guides_do_not_overlap_the_file_marker() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.results_view = ResultsView::FolderTree;
    state.selection = None;
    let mut file = entry("deep-file.jpg", 7);
    file.parent_folder = PathBuf::from(r"C:\a\b\c\d\e\f\g\h\i");
    file.full_path = file.parent_folder.join("deep-file.jpg");
    state.results = vec![file.clone()];
    state.total_results = 1;
    let summaries = file
        .parent_folder
        .ancestors()
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| FolderSummary {
            path: path.to_path_buf(),
            path_key: path_key(path),
            matching_files: u64::from(path == file.parent_folder),
        })
        .collect();
    state.load_folder_summaries(summaries);
    state.expand_ancestors_for_paths(std::slice::from_ref(&file.parent_folder));
    state.store_folder_child_page(
        &file.parent_folder,
        0,
        QueryPage {
            entries: vec![file.clone()],
            total: 1,
        },
    );

    let (output, _) = render(&context, &state, 1280.0, Vec::new());
    let name = text_shape_with_fragment(&output, "deep-file.jpg");
    let y = name.pos.y + name.galley.rect.height() * 0.5;
    let marker_left = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(circle) if (circle.center.y - y).abs() <= 1.0 => {
                Some(circle.center.x - circle.radius)
            }
            _ => None,
        })
        .expect("deep file marker is drawn");
    let mut vertical = Vec::new();
    let mut ticks = 0;
    for clipped in &output.shapes {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape {
            if stroke.color != egui::Color32::from_rgb(148, 163, 184) {
                continue;
            }
            if points[0].y < y && points[1].y > y {
                vertical.push(points[0].x);
                assert!(points[0].x < marker_left);
            } else if (points[0].y - y).abs() <= 1.0 && points[0].y == points[1].y {
                ticks += 1;
                assert!(points[0].x < points[1].x && points[1].x < marker_left);
            }
        }
    }
    assert_eq!(ticks, 1);
    assert!(!vertical.is_empty());
    assert!(vertical.windows(2).all(|pair| pair[0] < pair[1]));
}
