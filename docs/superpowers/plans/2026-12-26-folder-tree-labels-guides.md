# Folder Tree File Alignment and Guides Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Place file labels immediately after their dots and make Folder Tree depth and guides clearer without changing Flat List.

**Architecture:** Keep the existing full-width file button and interactions, replacing only the tree branch's centered allocation. Add local indentation and guide geometry in the results renderer; retain the shared style module unchanged.

**Tech Stack:** Rust, egui 0.31.1, existing headless layout tests.

## Global Constraints

- Refine Folder Tree in `src/ui/results.rs` and `src/ui/tests/results_layout.rs`.
- User-approved exception: remove only the obsolete tree-guide helper in `src/ui/results_style.rs` to avoid dead-code warnings.
- Keep Flat List rendering and behavior, Part 1/2, all shared style tokens, `theme.rs`, dialogs, business logic, IDs, actions, tooltips, and two-axis scrolling unchanged.
- Use a tree-local 20 logical px indentation step, increased from 16 px.
- Keep the existing 126 px indentation cap.
- Paint tree-local guides using solid `RGB(148, 163, 184)` strokes, one logical px wide.
- Preserve existing guide topology; accurate last-sibling connectors are deferred.
- Exercise 1280, 900, 760, and 440 logical px.
- Do not install dependencies or change manifests for this task.

---

### Task 1: Tree-only file alignment, indentation, and guide regression

**Files:**
- Modify: `src/ui/results.rs` (imports, local constants, `draw_tree_node`, `draw_file_name_cell`).
- Modify: `src/ui/results_style.rs` (remove only obsolete `draw_tree_guides`).
- Test: `src/ui/tests/results_layout.rs`.

**Interfaces:**
- Retain the signatures of `draw_tree_node` and `draw_file_name_cell`.
- Consume the existing `depth` argument: `depth > 0` identifies tree file rows; Flat List passes zero.
- Add `fn tree_indent(depth: usize) -> f32`.
- Add `fn draw_folder_tree_guides(painter: &egui::Painter, rect: egui::Rect, depth: usize, marker_left: f32)`.
- Reuse `initialized_state`, `render`, `text_position`, `text_shape_with_fragment`, `path_key`, `QueryPage`, and `FolderSummary` from the current tests.

- [ ] **Step 1: Add a short-name regression test before changing the renderer.**

Add this test to the existing test module:

```rust
#[test]
fn tree_short_file_labels_start_immediately_after_their_dots() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state();
        state.results_view = ResultsView::FolderTree;
        let entries: Vec<_> = ["README.md", "SKILL.md", "url-reference.md"]
            .into_iter()
            .map(|name| entry(name, 7))
            .collect();
        let folder = entries[0].parent_folder.clone();
        state.results = entries.clone();
        state.total_results = 3;
        state.selection = None;
        for summary in &mut state.folder_summaries {
            if summary.path == folder {
                summary.matching_files = 3;
            }
        }
        state.store_folder_child_page(
            &folder,
            0,
            QueryPage { entries, total: 3 },
        );
        let (output, _) = render(&context, &state, width, Vec::new());
        let mut starts = Vec::new();
        for name in ["README.md", "SKILL.md", "url-reference.md"] {
            let text = text_shape_with_fragment(&output, name);
            let center_y = text.pos.y + text.galley.rect.height() * 0.5;
            let dot = output.shapes.iter().find_map(|clipped| {
                match &clipped.shape {
                    egui::Shape::Circle(circle)
                        if circle.fill == egui::Color32::from_rgb(2, 132, 199)
                            && (circle.center.y - center_y).abs() <= 1.0 =>
                    {
                        Some(circle)
                    }
                    _ => None,
                }
            }).expect("file dot is drawn");
            let gap = text.pos.x - dot.center.x - dot.radius;
            assert!(
                (6.0..=32.0).contains(&gap),
                "{name} has a {gap}px gap after its dot at {width}px"
            );
            starts.push(text.pos.x);
        }
        for pair in starts.windows(2) {
            assert!((pair[0] - pair[1]).abs() <= 0.5);
        }
    }
}
```

The 32 px upper bound allows existing inter-widget spacing and button padding,
but not a width-dependent centering spacer.

In the existing hierarchy test, assert that `Library` starts 20 px after
the drive-root label (within 1 px), and the deepest folder starts 20 px after
`Library`. Both depths are below the cap.

Add guide assertions in that test using painted `LineSegment` shapes:

```rust
let guide_color = egui::Color32::from_rgb(148, 163, 184);
let guides: Vec<_> = output.shapes.iter().filter_map(|clipped| {
    match &clipped.shape {
        egui::Shape::LineSegment { points, stroke }
            if stroke.color == guide_color => Some((*points, *stroke)),
        _ => None,
    }
}).collect();
assert!(!guides.is_empty());
assert!(guides.iter().all(|(_, stroke)| (stroke.width - 1.0).abs() <= 0.01));
assert!(guides.iter().any(|(points, _)| points[0].x == points[1].x));
assert!(guides.iter().any(|(points, _)| points[0].y == points[1].y));
```

For each of the two existing file rows, find its dot by row y as in the
short-name test. Assert a horizontal guide exists on that dot's center y
and ends strictly before its left edge. The fixture has adjacent white
and zebra rows; deselect the fixture's selected file in this test when
checking those two backgrounds. Retain existing clipping assertions.

- [ ] **Step 2: Run the new tests and confirm the original behavior fails.**

Run `cargo test results_layout`.
Expected: short-name alignment and 20 px indentation/guide assertions fail
against the current renderer. If MSVC linking fails first, record the
environment blocker rather than claiming a red test.

- [ ] **Step 3: Replace centered allocation only for tree files.**

Construct the existing button once, retaining its label, selected state,
truncation, and frame settings. Replace its allocation with:

```rust
let button = egui::Button::new(entry.file_name.to_string_lossy().into_owned())
    .selected(state.result_selected(entry))
    .truncate()
    .frame(false);
let response = if depth > 0 {
    cell_ui.allocate_ui_with_layout(
        egui::vec2(name_width, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |name_ui| {
            name_ui.add(button.min_size(egui::vec2(name_width, 22.0)))
        },
    ).inner
} else {
    cell_ui.add_sized([name_width, 22.0], button)
}
.on_hover_text(entry.full_path.display().to_string());
```

Keep every subsequent response interaction unchanged. `add_sized` creates
a centered-and-justified child UI in egui 0.31.1; changing the outer layout
alone would not fix it. The explicit tree allocation retains the same
full-width button while its main alignment stays left.

- [ ] **Step 4: Add consistent local indentation and guide painting.**

Remove the shared `TREE_INDENT` and `draw_tree_guides` imports from this
module only. Refer to `super::TREE_INDENT + 4.0` for the new local step so
the existing parent constant remains used. Remove only the obsolete
`draw_tree_guides` helper from the style module, as explicitly approved.
Import `RESULTS_CELL_PADDING` from the existing style module.
Add:

```rust
const FOLDER_TREE_INDENT: f32 = super::TREE_INDENT + 4.0;
const FOLDER_TREE_GUIDE: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);

fn tree_indent(depth: usize) -> f32 {
    (depth as f32 * FOLDER_TREE_INDENT).min(126.0)
}

fn draw_folder_tree_guides(
    painter: &egui::Painter,
    rect: egui::Rect,
    depth: usize,
    marker_left: f32,
) {
    if depth == 0 {
        return;
    }
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let pixels_per_point = painter.pixels_per_point();
    let snap = |value: f32| {
        (value * pixels_per_point).round() / pixels_per_point
    };
    let stroke = egui::Stroke::new(1.0, FOLDER_TREE_GUIDE);
    let mut branch_x = None;
    for level in 0..depth {
        let x = snap(rect.left() + RESULTS_CELL_PADDING + 8.0 + tree_indent(level));
        if x >= marker_left - 2.0 {
            break;
        }
        painter.line_segment(
            [egui::pos2(x, snap(rect.top())), egui::pos2(x, snap(rect.bottom()))],
            stroke,
        );
        branch_x = Some(x);
    }
    if let Some(x) = branch_x {
        let y = snap(rect.center().y);
        painter.line_segment(
            [egui::pos2(x, y), egui::pos2(snap(marker_left - 2.0), y)],
            stroke,
        );
    }
}
```

Use `tree_indent(depth)` for folder indentation, `tree_indent(depth + 1)`
for files and load-more rows. Move guide painting to after marker allocation
so it uses the real marker edge, not an estimate that ignores egui spacing.
For folder rows, retain the caret button response in a local variable,
pass `caret_response.rect.left()` to the helper, and keep the existing
hover text and clicked action on that response. For file rows, pass
`marker.left()` after the existing `allocate_exact_size` call. Only paint
file guides when `depth > 0`.

Shared style tokens and `draw_flat_list` stay byte-for-byte unchanged.

- [ ] **Step 5: Verify the behavioral and boundary requirements.**

Run `cargo fmt --check` and `cargo test results_layout`.
If formatting fails, run `cargo fmt` and review the diff for unrelated
formatting changes. If tests fail, inspect actual text/guide positions and
fix the renderer or erroneous fixture, not the alignment threshold.

Run `cargo clippy --all-targets -- -D warnings` and `cargo test` with the
Rust/MSVC toolchain. Report any linker blocker explicitly.

Run `git diff --check` and `git diff -- src/ui/results.rs src/ui/tests/results_layout.rs`.
Verify no Flat List rendering, IDs, actions, tooltip text, or ScrollArea
configuration changed. Verify folder counts and long-name clipping using
the retained four-width tests.

- [ ] **Step 6: Commit verified source and tests only.**

```text
git add -- src/ui/results.rs src/ui/results_style.rs src/ui/tests/results_layout.rs
git commit -m "fix: align folder tree files and clarify guides" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

Do not merge or create a PR while tests remain blocked or failing.

## Plan self-review

- File alignment and full-width interactions: Steps 1-3.
- Indentation, capped geometry, stronger guides, and unchanged shared styles:
  Steps 1 and 4.
- All four widths, white/zebra rows, clipping, hierarchy, and Flat List:
  Steps 1 and 5, alongside retained tests.
- Deferred last-sibling tracking and MSVC verification limitation are explicit.
- No dependency changes, new production files, or unrelated refactoring.
