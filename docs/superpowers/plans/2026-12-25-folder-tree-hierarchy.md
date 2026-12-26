# Folder Tree Hierarchy and Alignment Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace compacted Folder Tree chains with real expandable folder/file rows while preserving Flat List and existing actions.

**Architecture:** Stop calling `compact_folder_chain` from `draw_tree_node`, so each `FolderTreeNode` renders as a separate row at its real depth. Keep existing expansion state and grid/scroll IDs, use existing segment names for left-aligned labels, and format full folder paths with ` > ` only in hover text.

**Tech Stack:** Rust, egui 0.31.1, Cargo unit tests.

## Global Constraints

- Modify only `src/ui/results.rs` and `src/ui/tests/results_layout.rs`.
- Do not modify `Flat List` rendering or behavior.
- Do not modify Part 1, Part 2, `theme.rs`, dialogs, business logic, widget/ScrollArea/table IDs, or two-axis scrolling.
- Preserve existing expansion state, `ApplicationAction` variants, context menus, and keyboard/double-click behavior.
- Exercise Folder Tree at 1280, 900, 760, and 440 logical px.

---

### Task 1: Replace the visible breadcrumb regression with hierarchy/alignment assertions

**Files:**
- Modify: `src/ui/tests/results_layout.rs`

**Interfaces:**
- Consumes: Existing `initialized_state`, `render`, `text_shape_with_fragment`, `text_position`, `text_right`, and `header_position` helpers.
- Produces: A test that proves real nested-folder rows, left-aligned segment labels, right-aligned counts, breadcrumb tooltips, and no clipping.

- [ ] **Step 1: Add the hierarchy test**

Replace the existing `folder_tree_compacted_labels_render_left_aligned_breadcrumbs_and_full_path_tooltips` test with this test.

```rust
#[test]
fn folder_tree_hierarchy_is_nested_left_aligned_and_clipped_to_name_cells() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state();
        state.results_view = ResultsView::FolderTree;
        let (output, _) = render(&context, &state, width, Vec::new());

        assert!(
            !text_positions(&output, "C:\\").is_empty(),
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
                    if (circle.center.y - (file_shape.pos.y + file_shape.galley.rect.height() * 0.5)).abs()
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
    let (tooltip_output, _) =
        render_at_time(&context, &state, 1280.0, Vec::new(), Some(3.0));
    let tooltip = super::folder_path_breadcrumb(&state.results[0].parent_folder);
    assert!(
        !text_positions(&tooltip_output, &tooltip).is_empty(),
        "folder tooltip should show the full chain formatted with breadcrumb separators"
    );
}
```

- [ ] **Step 2: Run the test and confirm it fails against the compacted renderer**

Run: `cargo test results_layout`

Expected: the hierarchy test fails because the renderer currently emits a
compacted chain in one folder row instead of separate actual folder/file rows.
If the MSVC linker is unavailable, record the environment blocker without
claiming a behavioral red result.

### Task 2: Render real Folder Tree hierarchy and update folder labels/tooltips

**Files:**
- Modify: `src/ui/results.rs`

**Interfaces:**
- Consumes: Existing `FolderTreeNode`, `draw_tree_guides`, `draw_styled_cell`, `draw_file_name_cell`, `state.folder_is_expanded`, and `ApplicationAction::ToggleTreeFolder`.
- Produces: Separate folder rows and file rows with real depth, left-aligned labels, right-aligned counts, and breadcrumb-formatted full-path folder tooltips.

- [ ] **Step 1: Stop compacting folder nodes in the renderer**

Inside `draw_tree_node`, replace:

```rust
let (label, node) = compact_folder_chain(node);
let expanded = state.folder_is_expanded(&node.path);
```

with:

```rust
let label = node.name.to_string_lossy().into_owned();
let expanded = state.folder_is_expanded(&node.path);
```

Leave `compact_folder_chain` in place for existing unit test/API compatibility;
do not call it from the renderer.

- [ ] **Step 2: Keep the folder label bounded and left-aligned**

Keep the existing caret, indentation, count reservation, 22 px label height,
and selected/button state. In the Name cell, allocate the label area with
`egui::Layout::left_to_right(egui::Align::Min)` and pass a segment-only
`LayoutJob` with `halign: egui::Align::Min`.

Keep the count in a right-aligned area. Do not add synthetic ` > ` text to the
visible folder label.

- [ ] **Step 3: Add breadcrumb-formatted full-path folder tooltips**

Add this display-only helper near `folder_breadcrumb_job`:

```rust
fn folder_path_breadcrumb(path: &std::path::Path) -> String {
    path.components()
        .filter_map(|component| match component {
            std::path::Component::Prefix(prefix) => {
                Some(prefix.as_os_str().to_string_lossy().trim_end_matches('\\').to_owned())
            }
            std::path::Component::RootDir => None,
            std::path::Component::CurDir => None,
            std::path::Component::ParentDir => Some("..".to_owned()),
            std::path::Component::Normal(name) => {
                Some(name.to_string_lossy().into_owned())
            }
        })
        .collect::<Vec<_>>()
        .join(" > ")
}
```

Replace the folder row hover text with:

```rust
.on_hover_text(folder_path_breadcrumb(&node.path))
```

Keep `SelectTreeFolder(node.path.clone())` and `ToggleTreeFolder(node.path.clone())`
unchanged.

- [ ] **Step 4: Leave file-name alignment and interactions unchanged except for left alignment**

Keep `draw_file_name_cell`, including marker, full-path hover, selection,
secondary selection, double-click open, and context menu. Verify its text
button uses the existing bounded Name-cell width and left alignment. Do not
change `draw_flat_list` or `draw_metadata_cells`.

- [ ] **Step 5: Run focused verification**

Run:

```text
cargo fmt --check
cargo test results_layout
git diff --check
```

Expected: formatting passes, the hierarchy test passes at all widths, and the
diff has no whitespace errors. If test compilation remains blocked by
`link.exe`, report that exact environment blocker.

- [ ] **Step 6: Review scope**

Run:

```text
git --no-pager diff --stat
git --no-pager diff -- src/ui/results.rs src/ui/tests/results_layout.rs
```

Expected: only those two source/test files changed. `draw_flat_list`,
toolbar, controls, dialogs, `theme.rs`, ScrollArea IDs, and Grid IDs remain
unchanged.

### Final verification

On a machine with the Rust/MSVC toolchain, run:

```text
cargo fmt --check
cargo test results_layout
cargo clippy --all-targets -- -D warnings
cargo test
```
