# Results Toolbar and Views Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restyle Part 3 of Shiori's results UI to match the approved prototype design and verify layout at the four requested widths.

**Architecture:** Keep rendering in `src/ui/results.rs`; add only small result-specific layout/style helpers and a focused headless egui test module. Preserve current Grid/ScrollArea identities, state transitions, and item interactions while making visible columns and row styling consistent.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, Cargo unit tests.

## Global Constraints

- Do not change Part 1, Part 2, dialogs, `theme.rs`, or business logic.
- Preserve the `scanned_results`, `shiori_folder_tree`, and `shiori_result_grid` IDs, existing tree construction, expansion, pagination, selection, context menus, and interaction responses.
- Use prototype logical viewport breakpoints: Size at 820 px, Modified at 960 px, Type at 740 px, and Flat List Folder at 780 px.
- Keep `ScrollArea::both` and its current ID so content that exceeds the viewport remains smoothly scrollable in both directions.
- Do not add sorting, dependencies, or test frameworks.
- On a machine with the Rust/MSVC toolchain, run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.

---

## File map

- Modify `src/ui/results.rs`: toolbar presentation/actions, tree/list composition, and the test-module declaration.
- Create `src/ui/results_style.rs`: private Part 3 colors, responsive column sizing, grid cell styling, and tree-guide helpers. It is nested under `results.rs`, not a global theme module.
- Create `src/ui/tests/results_layout.rs`: egui headless fixtures and layout/action regression tests. Attach this from `results.rs` so `src/ui/tests/controls_layout.rs` and its module wiring remain unchanged.

## Task 1: Add headless layout regression tests

**Files:**
- Modify: `src/ui/results.rs`
- Create: `src/ui/results_style.rs`
- Create: `src/ui/tests/results_layout.rs`

**Interfaces:**
- Consumes: Existing `draw_results_toolbar`, `draw_results`, `ApplicationState`, `Entry`, `FolderSummary`, and `ResultsView`.
- Produces: A test-only `results_layout_tests` module that can exercise private Part 3 rendering without changing the controls test module.

- [ ] **Step 1: Attach the focused test module**

Add near the end of `src/ui/results.rs`:

```rust
#[cfg(test)]
#[path = "tests/results_layout.rs"]
mod results_layout_tests;
```

- [ ] **Step 2: Create a reusable egui fixture and assert the responsive header contract**

In `src/ui/tests/results_layout.rs`, build one `ApplicationState` containing a selected long-named image beneath a nested folder, its `FolderSummary` ancestors, and expanded tree ancestors. Render the toolbar and populated result view with `egui::Context::run`, setting `RawInput.screen_rect` to each requested logical width. Use the existing `crate::theme::apply` before rendering.

Use the following exact width expectations in the breakpoint test:

```rust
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
```

For each width, render Folder Tree and Flat List separately. Assert that every expected header is drawn and every hidden header is absent. In Flat List, check the header positions are strictly increasing in the agreed order. Assert the long filename and parent path remain drawn as truncated cell text rather than causing later cells to shift.

- [ ] **Step 3: Add clipping and toolbar interaction assertions**

For every rendered output, compute each `Shape::Text` right edge as `shape.pos.x + shape.galley.rect.width()` and assert it is no farther right than its `ClippedShape.clip_rect.right() + 0.5`. Use visible text positions to synthesize pointer-move, primary-press, and primary-release frames for each new action button. With a selected result and enabled scan controls, assert the existing action variants are emitted. With no selection or disabled scan controls, assert no action is emitted.

Also assert `Rescan selected folder` is disabled when `pending_scan_target` is set. Do not invoke dispatch/reducer actions from the test.

- [ ] **Step 4: Run the new tests and confirm they expose the current mismatch**

Run: `cargo test results_layout`

Expected: The test module compiles and at least the responsive-header/action assertions fail against the current renderer because its breakpoints and toolbar actions do not yet match the approved design. If Cargo/MSVC is unavailable, record that toolchain limitation and leave code untouched until this focused command can run.

## Task 2: Implement responsive table cells and result styling

**Files:**
- Modify: `src/ui/results.rs`
- Test: `src/ui/tests/results_layout.rs`

**Interfaces:**
- Consumes: The test fixture and assertions from Task 1.
- Produces: A small visible-column description used consistently by tree/list headers and row cells; results-only style values and row/cell helpers.

- [ ] **Step 1: Add one shared visible-column description**

Add this private description and constructor in `results_style.rs`; pass the current view and `ui.ctx().screen_rect().width()` from each renderer:

```rust
#[derive(Clone, Copy)]
struct ResultsColumns {
    show_size: bool,
    show_modified: bool,
    show_type: bool,
    show_folder: bool,
}

fn results_columns(view: ResultsView, viewport_width: f32) -> ResultsColumns {
    ResultsColumns {
        show_size: viewport_width >= 820.0,
        show_modified: viewport_width >= 960.0,
        show_type: viewport_width >= 740.0,
        show_folder: view == ResultsView::FlatList && viewport_width >= 780.0,
    }
}
```

Use this same description for the header and every row. Do not decide column visibility from the inner Grid width, since the prototype breakpoints are logical window widths.

- [ ] **Step 2: Style headers and rows locally**

Define only the compact Part 3 palette and spacing in `results_style.rs`, based on the approved slate/sky tokens: slate header/surface, one-pixel slate dividers, white/even rows, light slate zebra/hover fills, and a sky-tinted selected fill. Keep the existing IDs. Preserve the Folder Tree guide/caret and Flat List file marker hit targets while aligning them in the Name cell.

Wrap filename and folder text in width-constrained, truncating egui labels. Keep the existing full actionable path in hover text. Keep metadata values non-wrapping. Apply zebra/hover/selected backgrounds across the visible row cells rather than changing the selection action response. Define the row palette and resolve a row's base fill with:

```rust
const RESULTS_WHITE: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
const RESULTS_STRIPE: egui::Color32 = egui::Color32::from_rgb(248, 250, 252);
const RESULTS_HOVER: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
const RESULTS_SELECTED: egui::Color32 = egui::Color32::from_rgb(224, 242, 254);

fn results_row_fill(selected: bool, hovered: bool, striped: bool) -> egui::Color32 {
    if selected {
        RESULTS_SELECTED
    } else if hovered {
        RESULTS_HOVER
    } else if striped {
        RESULTS_STRIPE
    } else {
        RESULTS_WHITE
    }
}
```

- [ ] **Step 3: Emit matching headers and data cells**

Use the visible-column description to emit Flat List cells in exactly this order: Name, Folder, Size, Modified, Type. Emit only visible columns and never leave an unconditional placeholder that shifts a later cell.

For Folder Tree, emit the name first, then visible Size, Modified, and Type cells. Keep each folder's `matching_files` text visible beside its name (including at 440 px), and place the `Folder` marker only in the Type cell when that column is visible. File rows emit metadata in the same order as their visible headers. Keep “Load more files” under the name column without creating a metadata cell.

Keep the current Grid IDs and `ScrollArea::both` ID/bounds. Preserve the existing `ApplicationAction` emissions for tree toggles, folder filtering, result selection, double-click open, and context menus.

- [ ] **Step 4: Run the table layout tests**

Run: `cargo test results_layout`

Expected: The breakpoint, cell-order, header/data alignment, long-text clipping, and both-view rendering assertions pass. If a column assertion fails, fix the shared visible-column mapping rather than adding a special case to only the header or one row type.

- [ ] **Step 5: Commit the table styling**

```text
git add src/ui/results.rs src/ui/tests/results_layout.rs
git commit -m "style: align results table with prototype"
```

## Task 3: Restyle the toolbar and expose existing actions

**Files:**
- Modify: `src/ui/results.rs`
- Test: `src/ui/tests/results_layout.rs`

**Interfaces:**
- Consumes: Existing `draw_split_row`, `page_summary`, `ApplicationState`, and result column styling from Task 2.
- Produces: A wrapped prototype-aligned toolbar that dispatches only the existing action variants.

- [ ] **Step 1: Keep the segmented view switch and pagination behavior**

Retain the `ResultsView` loop and `SetResultsView` emission. Keep `page_summary`, Previous, Next, and their existing bounds checks. Apply compact local styling to the view switch and disabled pagination buttons without changing selection behavior or adding sort state.

- [ ] **Step 2: Add buttons using existing selection/scan gating**

Add a concise helper for the selected-result toolbar actions. Use the same gating as the context menu:

```rust
fn draw_results_actions(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let can_act = state.selection.is_some() && !state.scan_controls_disabled();
    let can_rescan = can_act && state.pending_scan_target.is_none();
    if ui
        .add_enabled(can_act, egui::Button::new("Open"))
        .clicked()
    {
        actions.push(ApplicationAction::OpenSelectedFile);
    }
    if ui
        .add_enabled(can_act, egui::Button::new("Open containing folder"))
        .clicked()
    {
        actions.push(ApplicationAction::OpenSelectedFolder);
    }
    if ui
        .add_enabled(can_rescan, egui::Button::new("Rescan selected folder"))
        .clicked()
    {
        actions.push(ApplicationAction::RequestFolderRescan);
    }
}
```

Keep `Open with…` in the context menu only.

- [ ] **Step 3: Apply toolbar surface, borders, and responsive grouping**

Place the toolbar on the compact slate surface with prototype-like horizontal/vertical padding, small typography, and a crisp lower border. Keep the view switch and actions grouped at the left and result summary/pagination grouped at the right. Reuse the current split threshold: retain the wide split layout above it and stack the right group below the left group below it. Use wrapped left controls at narrow widths and hide the vertical divider when the groups wrap. Do not modify the shared `draw_split_row` implementation or `controls.rs`.

Use local slate colors and draw the lower border using the toolbar's final rect rather than changing `theme.rs` or the shared split-row helper:

```rust
const RESULTS_TOOLBAR_SURFACE: egui::Color32 = egui::Color32::from_rgb(248, 250, 252);
const RESULTS_BORDER: egui::Color32 = egui::Color32::from_rgb(226, 232, 240);

let response = egui::Frame::new()
    .fill(RESULTS_TOOLBAR_SURFACE)
    .inner_margin(egui::Margin::symmetric(12, 8))
    .show(ui, |ui| {
        draw_split_row(ui, actions, RESULTS_PAGINATION_WIDTH, add_left, add_right);
    });
let rect = response.response.rect;
ui.painter().line_segment(
    [rect.left_bottom(), rect.right_bottom()],
    egui::Stroke::new(1.0, RESULTS_BORDER),
);
```

- [ ] **Step 4: Verify toolbar layout and action gating**

Run: `cargo test results_layout`

Expected: At 1280, 900, 760, and 440 px, the view switch, action buttons, and pagination text stay within their clip bounds; wrapped rows do not overlap; selected/enabled clicks emit exactly one corresponding existing action; unselected/disabled clicks emit none.

- [ ] **Step 5: Commit the toolbar**

```text
git add src/ui/results.rs src/ui/tests/results_layout.rs
git commit -m "style: refine results toolbar layout"
```

## Task 4: Final verification

**Files:**
- Verify: `src/ui/results.rs`
- Verify: `src/ui/tests/results_layout.rs`

- [ ] **Step 1: Check formatting**

Run: `cargo fmt --check`

Expected: Exit code 0 with no formatting diff.

- [ ] **Step 2: Run Clippy**

Run: `cargo clippy --all-targets -- -D warnings`

Expected: Exit code 0 with no warnings promoted to errors.

- [ ] **Step 3: Run all tests**

Run: `cargo test`

Expected: All unit and integration tests pass, including the new results-layout tests.

- [ ] **Step 4: Compare the UI against the prototype**

On a Windows/MSVC machine, visually inspect both views at 1280, 900, 760, and 440 px. Confirm the toolbar wraps cleanly, no controls are clipped, folder guides/markers align, long names and paths truncate with hover text, row highlights remain visible, and both scroll axes still work when content exceeds the viewport.

## Plan self-review

- **Spec coverage:** Toolbar styling/actions, responsive wrapping, exact column breakpoints/order, tree rows/guides, truncation/tooltips, palette/borders/spacing, existing IDs/interactions, and headless tests all have explicit tasks.
- **Scope:** Only `results.rs` and the new results-layout test file are changed; Part 1, Part 2, dialogs, and global theme are excluded.
- **Type consistency:** The tests use existing `ApplicationState`, `Entry`, `FolderSummary`, `ResultsView`, and `ApplicationAction` types. The implementation uses the approved existing actions and introduces no public API or dependency.
- **Ambiguity check:** Folder match counts stay visible beside tree folder names even when metadata columns are hidden; the Type column shows `Folder` only when visible.
