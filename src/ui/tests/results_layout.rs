use super::*;
use crate::index::{FolderSummary, QueryPage};
use crate::paths::path_key;
use crate::scanner::{Category, Mode};
use std::path::PathBuf;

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
fn folder_tree_compacted_labels_render_left_aligned_breadcrumbs_and_full_path_tooltips() {
    let mut breadcrumb_x: Option<f32> = None;
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state();
        state.results_view = ResultsView::FolderTree;
        let (output, _) = render(&context, &state, width, Vec::new());

        let breadcrumb = text_shape_with_fragment(&output, " > ");
        assert!(breadcrumb
            .galley
            .job
            .text
            .contains("deeply-nested-folder-name"));
        let separator = breadcrumb
            .galley
            .job
            .sections
            .iter()
            .find(|section| &breadcrumb.galley.job.text[section.byte_range.clone()] == " > ")
            .expect("breadcrumb separator has its own styled text section");
        assert_eq!(separator.format.color, super::style::RESULTS_MUTED);

        if let Some(previous_x) = breadcrumb_x {
            assert!(
                (breadcrumb.pos.x - previous_x).abs() <= 1.0,
                "breadcrumb should remain left-aligned at {width}px"
            );
        } else {
            breadcrumb_x = Some(breadcrumb.pos.x);
        }

        let count_shape = text_shape_with_fragment(&output, "2 matching file(s)");
        let breadcrumb_center_y = breadcrumb.pos.y + breadcrumb.galley.rect.height() * 0.5;
        let count_center_y = count_shape.pos.y + count_shape.galley.rect.height() * 0.5;
        assert!(
            (count_center_y - breadcrumb_center_y).abs() <= 1.0,
            "folder count should share the breadcrumb row at {width}px"
        );
        assert!(
            breadcrumb.pos.x + breadcrumb.galley.rect.width() <= count_shape.pos.x,
            "breadcrumb should truncate before the folder count at {width}px"
        );
        assert!(
            text_right(&output, "2 matching file(s)") > breadcrumb.pos.x,
            "folder count should be placed on the right of the breadcrumb at {width}px"
        );

        let next_header = if width >= 820.0 {
            Some("Size")
        } else if width >= 740.0 {
            Some("Type")
        } else {
            None
        };
        if let Some(next_header) = next_header {
            let next_position = header_position(&output, next_header).unwrap();
            let expected_right = next_position.x
                - super::style::RESULTS_COLUMN_GAP
                - 2.0 * super::style::RESULTS_CELL_PADDING;
            assert!(
                (text_right(&output, "2 matching file(s)") - expected_right).abs() <= 2.0,
                "folder count should align to the Name-cell right padding at {width}px"
            );
        } else {
            assert!(
                text_right(&output, "2 matching file(s)") <= width,
                "folder count should stay inside the viewport at {width}px"
            );
        }

        let caret = ["v", ">"]
            .into_iter()
            .flat_map(|label| text_positions(&output, label))
            .find(|position| (position.y - breadcrumb.pos.y).abs() <= 1.0)
            .expect("folder row caret is drawn");
        assert!(
            caret.x < breadcrumb.pos.x,
            "breadcrumb should start after the caret at {width}px"
        );
    }

    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state();
    state.results_view = ResultsView::FolderTree;
    let path = state.results[0].parent_folder.display().to_string();
    let (output, _) = render_at_time(&context, &state, 1280.0, Vec::new(), Some(1.0));
    let label_position = text_shape_with_fragment(&output, " > ").pos + egui::vec2(4.0, 4.0);
    let _ = render_at_time(
        &context,
        &state,
        1280.0,
        vec![egui::Event::PointerMoved(label_position)],
        Some(2.0),
    );
    let (tooltip_output, _) = render_at_time(&context, &state, 1280.0, Vec::new(), Some(3.0));
    assert!(
        !text_positions(&tooltip_output, &path).is_empty(),
        "folder hover tooltip should show the full path"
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
            0 => assert!(matches!(
                actions.as_slice(),
                [ApplicationAction::OpenSelectedFile]
            )),
            1 => assert!(matches!(
                actions.as_slice(),
                [ApplicationAction::OpenSelectedFolder]
            )),
            _ => assert!(matches!(
                actions.as_slice(),
                [ApplicationAction::RequestFolderRescan]
            )),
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
