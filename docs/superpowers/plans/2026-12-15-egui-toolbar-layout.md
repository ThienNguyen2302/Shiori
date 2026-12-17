# egui Toolbar Layout Reorganization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reorganize the egui filter, scan, results-action, and table layouts to match the spatial hierarchy of `shiori_desktop_ui_prototype.html` without changing scanning, indexing, filtering, or tree behavior.

**Architecture:** Keep the layout changes in `src/ui.rs`. Add one helper that places a left content closure beside a right-aligned closure when there is room and stacks the cohesive groups at narrower widths; use it for the filter/scan row and results toolbar. Move folder controls to a separate strip and add explicit grid spacing, leaving state/action handling in the existing controls.

**Tech Stack:** Rust 2021, `eframe`/`egui` pinned to `=0.31.1`, Cargo.

## Global Constraints

- Colors, borders, rounding, and fonts (`src/theme.rs` is unchanged).
- The top-bar privilege pill and any new active-target chip are out of scope.
- No new dependencies.
- Scanning, elevation (`runas`), indexing, filtering, and tree behavior are unchanged.
- `src/scan_menu.rs` logic and its tests are unchanged.
- Every `ApplicationAction` dispatched today is still dispatched from the same control, under the same conditions.
- Preserve the folder-action rendering and enabled conditions from the current `draw_scan_filter_bar`: `Use selected folder` is always rendered and enabled only when `selection.is_some() && !scan_controls_disabled()`; the current-folder/`All folders` label is always rendered; `Open folder` and `Clear folder` are rendered only when `parent_filter.is_some()`; `Open folder` is enabled only when `!scan_controls_disabled()`.
- `month_filter_error` remains shown below the filter controls, in error color.
- Pagination, drive-rooted tree anchoring, `path_key` merging, and expand and collapse state are unchanged.
- Use a 760 px split-row threshold, a 320 px scan group reservation, and a 300 px pagination reservation; verify actual fit in the running UI.
- Below the split threshold, the left and right clusters use separate rows. The
  right cluster stays right-aligned and its controls stay together.

---

## File Structure

- Modify `src/ui.rs` only:
  - Add the split-row width constants next to the existing UI constants.
  - Add the shared `draw_split_row` helper.
  - Refactor `draw_scan_filter_bar` into filter controls, scan controls, and a folder-scope strip.
  - Refactor `draw_results_toolbar` into left actions and right pagination.
  - Add spacing to the existing folder-tree and flat-list `egui::Grid`s.
- Do not modify `src/scan_menu.rs`, `src/theme.rs`, or the HTML prototype. The prototype is a visual reference, not an implementation target.

## Task 1: Split the Filter and Scan Controls

**Files:**
- Modify: `src/ui.rs` constants near `TREE_INDENT` and `draw_scan_filter_bar` around line 2042.
- Test: Existing `src/ui.rs` unit tests and the Cargo test suite; no new rendering test is planned for this layout-only change.

**Interfaces:**
- Consumes: `ApplicationState`, `ApplicationAction`, `ScanMenuItem`, and the existing `scan_menu::scan_menu_items` / `scan_menu_action` functions.
- Produces: `draw_split_row`, `draw_filter_controls`, `draw_scan_group`, and `draw_folder_scope_strip`, all private to `src/ui.rs`. Keep the closure signature for the shared helper exactly:

```rust
fn draw_split_row(
    ui: &mut egui::Ui,
    actions: &mut Vec<ApplicationAction>,
    right_width: f32,
    add_left: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
    add_right: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
)
```

- Constants: `SPLIT_ROW_MIN_WIDTH: f32 = 760.0`, `SCAN_GROUP_WIDTH: f32 = 320.0`, and `RESULTS_PAGINATION_WIDTH: f32 = 300.0`.

- [x] **Step 1: Add the layout constants and helper**

Add the three constants next to `TREE_INDENT` and `ERROR_COLOR`. The helper checks `ui.available_width()` before allocating the left region:

```rust
fn draw_split_row(
    ui: &mut egui::Ui,
    actions: &mut Vec<ApplicationAction>,
    right_width: f32,
    add_left: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
    add_right: impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>),
) {
    if ui.available_width() < SPLIT_ROW_MIN_WIDTH {
        ui.vertical(|ui| {
            add_left(ui, actions);
            let row_width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, 0.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| add_right(ui, actions),
            );
        });
        return;
    }

    ui.horizontal(|ui| {
        let left_width =
            (ui.available_width() - right_width - ui.spacing().item_spacing.x).max(0.0);
        ui.allocate_ui(egui::vec2(left_width, 0.0), |ui| {
            ui.horizontal_wrapped(|ui| add_left(ui, actions));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add_right(ui, actions);
        });
    });
}
```

Each right-side closure controls its own child order. `draw_scan_group` uses `ui.horizontal` so the target label and scan button stay together; pagination uses `ui.horizontal` so `Previous`, the page summary, and `Next` remain a single group. Do not retain both closures for later calls; each is `FnOnce`.

- [x] **Step 2: Separate filter controls, scan controls, and folder actions**

Change `draw_scan_filter_bar` to call `draw_split_row` with the filter controls on the left and scan group on the right, then draw the folder-scope strip below it and the existing month error after that:

```rust
draw_split_row(
    ui,
    actions,
    SCAN_GROUP_WIDTH,
    |ui, actions| draw_filter_controls(ui, state, actions),
    |ui, actions| draw_scan_group(ui, state, actions),
);
draw_folder_scope_strip(ui, state, actions);
if let Some(error) = &state.month_filter_error {
    ui.colored_label(ERROR_COLOR, error.as_str());
}
```

Move the existing search, Type, Drive, Month, and Clear all filters controls intact into `draw_filter_controls`; set the search input desired width to `200.0`. Keep the existing filter action payloads and ordering. Move the scan target label and existing `theme::primary_scope` / `Scan ▾` menu intact into `draw_scan_group`; use `ui.horizontal` so the target label is first and the button follows on the same row. Keep the target label at its current 150 px size with truncation and the full path on hover, the menu minimum width at 280 px, and the call to `scan_menu::scan_menu_items` unchanged. The scan group must not add a separate `Rescan` button.

Move the folder label and folder actions into `draw_folder_scope_strip`. Keep the existing behavior exactly:

```rust
let folder_label = state
    .parent_filter
    .as_deref()
    .map(|path| path.display().to_string())
    .unwrap_or_else(|| "All folders".to_owned());
ui.add_sized(
    [150.0, ui.spacing().interact_size.y],
    egui::Label::new(folder_label.clone()).truncate(),
)
.on_hover_text(folder_label);

if ui
    .add_enabled(
        state.selection.is_some() && !state.scan_controls_disabled(),
        egui::Button::new("Use selected folder"),
    )
    .clicked()
{
    if let Some(parent) = state
        .selection
        .as_ref()
        .map(|entry| entry.parent_folder.clone())
    {
        actions.push(ApplicationAction::SetParentFilter(Some(parent)));
    }
}
if state.parent_filter.is_some() {
    if ui
        .add_enabled(
            !state.scan_controls_disabled(),
            egui::Button::new("Open folder"),
        )
        .clicked()
    {
        actions.push(ApplicationAction::OpenFilterFolder);
    }
    if ui.button("Clear folder").clicked() {
        actions.push(ApplicationAction::SetParentFilter(None));
    }
}
```

Render the strip with `ui.horizontal_wrapped`. Do not hide the `Use selected folder` button or the `All folders` label: the current implementation renders both even when their corresponding folder action is unavailable.

- [ ] **Step 3: Run formatting and behavior tests**

Run:

```powershell
cargo fmt --check
cargo test
```

Expected: both commands exit successfully. Formatting failure means run `cargo fmt`, inspect the resulting diff, then rerun both commands. Existing UI tests must still pass; no scan-menu behavior or tests should change.

## Task 2: Separate Results Actions from Pagination

**Files:**
- Modify: `src/ui.rs` `draw_results_toolbar` around line 2314.
- Test: Existing `src/ui.rs` tests and the Cargo suite; no new rendering test is planned.

**Interfaces:**
- Consumes: `draw_split_row` from Task 1, `ApplicationState`, and `ApplicationAction`.
- Produces: the same private `draw_results_toolbar` signature and the existing action dispatch behavior.

- [x] **Step 1: Put view controls and item actions on the left**

Move the existing view toggle and the existing `can_open` / action-button code into the left closure. Keep the two view labels and these dispatches unchanged: `SetResultsView`, `OpenSelectedFile`, `OpenSelectedWith`, `OpenSelectedFolder`, and `RequestFolderRescan`. Keep the existing enabled conditions, including `pending_scan_target.is_none()` for `Rescan selected folder`.

- [x] **Step 2: Put pagination on the right**

Use `draw_split_row(ui, actions, RESULTS_PAGINATION_WIDTH, left, right)`. In the right closure, use an inner `ui.horizontal` and preserve the order `Previous`, `page_summary(state)`, `Next`. Keep the current enable conditions and dispatches (`PreviousPage`, `NextPage`). Remove only the separator that currently precedes `Previous`.

- [ ] **Step 3: Run formatting and behavior tests**

Run:

```powershell
cargo fmt --check
cargo test
```

Expected: both commands exit successfully, with pagination and toolbar-related existing UI tests still passing.

## Task 3: Add Table Breathing Room

**Files:**
- Modify: `src/ui.rs` `draw_folder_tree` grid `shiori_folder_tree` around line 2427 and `draw_flat_list` grid `shiori_result_grid` around line 2529.
- Test: Existing folder-tree and UI tests in `src/ui.rs`; no new rendering test is planned.

**Interfaces:**
- Consumes: the existing grid contents, responsive width checks, and tree / flat-list state.
- Produces: the same grid structure and behavior with explicit `[16.0, 6.0]` spacing.

- [x] **Step 1: Set horizontal and vertical spacing on both grids**

Add `.spacing([16.0, 6.0])` between `.striped(true)` and `.num_columns(...)` on both grids:

```rust
egui::Grid::new("shiori_folder_tree")
    .striped(true)
    .spacing([16.0, 6.0])
    .num_columns(4)
```

```rust
egui::Grid::new("shiori_result_grid")
    .striped(true)
    .spacing([16.0, 6.0])
    .num_columns(5)
```

Do not alter `draw_header_row`, tree node construction, `path_key` handling, pagination, folder expansion, or the existing 320 / 420 / 620 px column-visibility breakpoints.

- [ ] **Step 2: Run formatting and behavior tests**

Run:

```powershell
cargo fmt --check
cargo test
```

Expected: both commands exit successfully; folder-tree, pagination, and list behavior remain unchanged.

## Task 4: Validate the Complete Layout

**Files:**
- Verify: `src/ui.rs`.
- Reference: `shiori_desktop_ui_prototype.html`.

**Interfaces:**
- Consumes: all layout changes from Tasks 1–3.
- Produces: verified formatting, lint, test, and visual-check results; no further source changes unless a specific failure is found.

- [ ] **Step 1: Run the required repository checks**

Run these commands from the repository root:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: each command exits with status 0. If one fails, fix only failures caused by this layout work, then rerun the failing command and the full three-command set.

- [ ] **Step 2: Compare the running UI with the prototype**

Run the app with `cargo run`. Compare against `shiori_desktop_ui_prototype.html` at a normal desktop width (about 1024 px) and a narrow width (640 px). Confirm:

1. At about 1024 px, filters occupy the left cluster and the scan target plus `Scan ▾` occupy the right cluster.
2. At 640 px, the split-row helper stacks its groups; the scan target/button and pagination controls stay together on their own right-aligned rows.
3. In `shiori_desktop_ui_prototype.html` lines 134–139, confirm the filter group is left aligned and the scan group is positioned to its right.
4. In `shiori_desktop_ui_prototype.html` lines 222–249, confirm target display precedes the `Scan ▾` button and the target has truncation plus a full-value title. In Shiori, confirm the 150 px label, 8 px item gap, and button fit within the 320 px reservation (162 px remains for the button).
5. Folder-scope controls are below the filter/scan row, and their existing visibility and enabled behavior remains unchanged.
6. The results view toggle and item actions are on the left; `Previous`, the page indicator, and `Next` are together on the right at normal width and on a separate right-aligned row at narrow width.
7. The tree and flat-list columns have visibly consistent horizontal and vertical breathing room, and the existing conditional columns still appear at their current breakpoints.
8. The prototype's spatial hierarchy is matched without adding the privilege pill, a new target chip, visual polish, or changing the scan menu.

If the right cluster does not fit its 320 px reservation, or pagination does not fit 300 px, adjust only the corresponding width constant based on observed rendered widths, then repeat this visual check and the repository checks.

- [ ] **Step 3: Record discrepancies and verification**

Report the check results and any remaining prototype mismatch. If the application could not be visually run in the available environment, say that the comparison was code-level only; do not claim a visual check was completed.

## Plan Self-Review

- **Spec coverage:** filter/scan split and wrapping are in Task 1; folder-scope placement and unchanged action conditions are in Task 1; results toolbar placement is in Task 2; grid spacing and preserved breakpoints are in Task 3; formatting, Clippy, tests, and prototype comparison are in Task 4.
- **Visibility consistency:** the design spec and plan both preserve the current behavior: `Use selected folder` and the current-folder label are always rendered, while `Open folder` and `Clear folder` appear only when a folder filter is active.
- **Placeholder scan:** no TBD/TODO steps or unspecified test names are used.
- **Type consistency:** all new helper signatures use `&mut egui::Ui`, `&mut Vec<ApplicationAction>`, `FnOnce` closures, and `f32` widths consistently.
