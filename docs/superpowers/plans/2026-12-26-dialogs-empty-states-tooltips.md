# Dialogs, Empty/Scanning States, and Long-Path Tooltips Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Keep dialog, empty/scanning state, and path-tooltip content readable and bounded at 1280, 900, 760, and 440 logical px without changing application behavior.

**Architecture:** Add a small UI-only layout module for shared width, text, and empty-state rendering. Adapt the existing dialog and results renderers without changing their actions or existing widget/scroll IDs. Exercise actual egui output and pointer interactions in headless tests.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, existing Cargo and headless egui tests.

## Global Constraints

- Implement the approved `docs/superpowers/specs/2026-12-26-dialogs-empty-states-tooltips-design.md`; the scanning hint was corrected with the user's approval because scan results are staged until a successful commit.
- Test viewport widths `1280.0`, `900.0`, `760.0`, and `440.0` logical px, with a 600 px viewport height.
- Preserve business logic, reducer/application state transitions, existing widget, grid, table, and scroll-area IDs, selection, context menus, two-axis scrolling, and filter/mode behavior.
- Preserve all dialog triggers, button actions, keyboard/click dismissal, cancellation rules, and the previous live results during a scan.
- Folder Tree pagination stays hidden; Flat List pagination stays unchanged.
- Only display strings may be shortened; never change actionable `PathBuf` values or path identity.
- Tooltips include the complete original display string or complete ` > ` chain, including very long unbroken and non-ASCII components.
- No dependencies or manifest changes. Keep new `src/*.rs` files at or below 500 lines; the hook warns above 500 and rejects new files above 800.
- Do not stage or commit unrelated changes. The untracked `plans.txt` is user-owned.
- Run `cargo fmt --check`, focused UI/layout tests, `cargo clippy --all-targets -- -D warnings`, and `cargo test`. Report a missing MSVC linker or other toolchain limitation explicitly.

## File Map

- Create `src/ui/dialog_layout.rs`: shared viewport cap, wrapped text, path label, tooltip, stable counter, and empty block. No state or actions.
- Modify `src/ui/mod.rs`: register `dialog_layout`; register the new test module through `src/ui/tests/mod.rs`.
- Modify `src/ui/dialogs.rs`: apply the helpers to the three existing windows, scan progress, header path, and admin hover message.
- Modify `src/ui/results.rs`: render the empty branch and use the tooltip helper on existing responses; do not modify grid, scroll, or interaction logic.
- Create `src/ui/tests/dialog_layout.rs`: headless dialog, empty state, progress, tooltip and interaction regressions.
- Retain `src/ui/tests/results_layout.rs` and its existing hierarchy, pagination, hit-target, and scroll assertions.

---

### Task 1: Shared geometry and truthful empty/scanning states

**Files:**
- Create: `src/ui/dialog_layout.rs`
- Modify: `src/ui/mod.rs`
- Modify: `src/ui/results.rs` (`draw_results` only)
- Modify: `src/ui/tests/mod.rs`
- Create: `src/ui/tests/dialog_layout.rs`

**Interfaces:**
- Produce `pub(super) fn dialog_max_width(viewport_width: f32) -> f32`.
- Produce `pub(super) fn centered_empty_state(ui: &mut egui::Ui, title: &str, hint: &str)`.
- Consume `ApplicationState::{results, active_job, active_mode, mode_scan_state}` without changing them.

- [ ] **Step 1: Add failing state-rendering tests.** Register `mod dialog_layout;` in `src/ui/tests/mod.rs`, then create `src/ui/tests/dialog_layout.rs`:

```rust
use super::*;
use crate::ui::results::draw_results;

const WIDTHS: [f32; 4] = [1280.0, 900.0, 760.0, 440.0];

fn render_results(
    context: &egui::Context,
    state: &ApplicationState,
    width: f32,
) -> egui::FullOutput {
    context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 600.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw_results(ui, state, &mut Vec::new());
            });
        },
    )
}

fn text_shape<'a>(output: &'a egui::FullOutput, text: &str) -> &'a egui::epaint::TextShape {
    output.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape),
        _ => None,
    }).unwrap_or_else(|| panic!("missing text: {text}"))
}

fn scan(mode: Mode) -> ActiveJob {
    ActiveJob::Scan {
        mode,
        kind: ScanKind::Full,
        scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))],
        count: 0,
        current_directory: None,
        cancel_requested: false,
    }
}

#[test]
fn empty_results_use_the_correct_state_and_stay_centered() {
    for width in WIDTHS {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state(Mode::Media);
        state.results.clear();
        state.mode_scan_state = [false, false];
        let output = render_results(&context, &state, width);
        let unscanned = "This mode has no indexed results yet. Start its scan explicitly when ready.";
        let text = text_shape(&output, unscanned);
        assert!(text.pos.x >= 0.0);
        assert!(text.pos.x + text.galley.rect.width() <= width);

        state.mode_scan_state = [true, false];
        let output = render_results(&context, &state, width);
        text_shape(&output, "No indexed results match the current filters.");

        state.active_job = Some(scan(Mode::Media));
        let output = render_results(&context, &state, width);
        let scanning = text_shape(&output, "Scanning… Results update after a successful scan.");
        let scanning_center = scanning.pos.x + scanning.galley.rect.width() / 2.0;
        assert!((scanning_center - width / 2.0).abs() < 12.0);

        state.active_job = Some(scan(Mode::Docs));
        let output = render_results(&context, &state, width);
        text_shape(&output, "No indexed results match the current filters.");
    }
}
```

The test module is a descendant of `ui`; it can access the private `results` module. If a visibility diagnostic occurs, import the existing `super::super::draw_results` re-export instead.

- [ ] **Step 2: Run the regression.** Run `cargo test empty_results_use_the_correct_state_and_stay_centered`. Expected: the new scanning text is missing before implementation. If linking fails because `link.exe` is absent, record the exact error; use `cargo check --tests` for type checking, and do not claim a runtime pass.

- [ ] **Step 3: Register the helper.** Add `mod dialog_layout;` next to `mod dialogs;` in `src/ui/mod.rs`. Create the file with:

```rust
pub(super) fn dialog_max_width(viewport_width: f32) -> f32 {
    (viewport_width - 32.0).clamp(0.0, 480.0)
}

pub(super) fn centered_empty_state(ui: &mut egui::Ui, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.set_max_width(dialog_max_width(ui.ctx().screen_rect().width()));
        ui.add(egui::Label::new(title).wrap());
        if !hint.is_empty() {
            ui.add_space(4.0);
            ui.add(egui::Label::new(hint).wrap());
        }
    });
}
```

The cap has 16 px viewport margins and never exceeds 480 px. For zero or sub-32 px viewports it returns zero rather than a negative number; do not force a minimum wider than the viewport.

- [ ] **Step 4: Replace only the empty branch.** Import `super::dialog_layout::centered_empty_state` in `src/ui/results.rs` and replace the `if state.results.is_empty()` body with:

```rust
if state.results.is_empty() {
    let scanning_current_mode = matches!(
        &state.active_job,
        Some(super::ActiveJob::Scan { mode, .. }) if *mode == state.active_mode
    );
    let (title, hint) = if scanning_current_mode {
        ("Scanning… Results update after a successful scan.", "")
    } else if state.mode_scanned(state.active_mode) {
        ("No indexed results match the current filters.", "Try changing or clearing the filters.")
    } else {
        (
            "This mode has no indexed results yet. Start its scan explicitly when ready.",
            "Choose a scan target when you are ready.",
        )
    };
    centered_empty_state(ui, title, hint);
    return;
}
```

Do not touch the `ScrollArea::both()` branch. The scanning copy must not promise incremental results. Do not select scanning copy for a different mode or a repair job.

- [ ] **Step 5: Verify.** Run `cargo test empty_results_use_the_correct_state_and_stay_centered` and `cargo test toolbar_pagination_is_only_available_in_flat_list`. Expected: both pass. Also add a repair-job case and check text positions before/after `results_view` changes; the empty block must not move horizontally for a fixed viewport.

---

### Task 2: Bounded wrapped paths and dialogs

**Files:**
- Modify: `src/ui/dialog_layout.rs`
- Modify: `src/ui/dialogs.rs`
- Modify: `src/ui/tests/dialog_layout.rs`

**Interfaces:**
- Consume `dialog_max_width(viewport_width: f32) -> f32`.
- Produce `pub(super) fn path_label(ui: &mut egui::Ui, path: &str) -> egui::Response`.
- Produce `pub(super) fn stable_count_label(ui: &mut egui::Ui, count: u64) -> egui::Response`.
- Produce `pub(super) fn path_tooltip(response: egui::Response, text: &str) -> egui::Response`.
- Preserve `draw_scan_confirmation`, `draw_scan_progress_popup`, and `draw_missing_file_notice` signatures and action dispatch.

- [ ] **Step 1: Add dialog regression fixtures.** In `src/ui/tests/dialog_layout.rs`, add a renderer that calls all three existing dialog functions within `context.run` using `screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(width, 600.0))`. Return both `egui::FullOutput` and the `Vec<ApplicationAction>`. Build confirmation with `state.pending_scan = Some(ScanRequest { mode: Mode::Media, scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))] })`, scanning with `state.active_job = Some(scan(Mode::Media))`, and a notice with `state.missing_file_notice = Some("File no longer available.".to_owned())`.

For each width, test each dialog separately. Locate text shapes by exact text and verify the actual painted text rectangle is contained in both its `ClippedShape::clip_rect` and the screen. Check `Full Scan (Administrator)`, `Standard Scan`, and `Cancel` occupy distinct vertical positions; check `Dismiss` is below the notice. Repeat the scanning test with `count` 0, 999, 1_000_000, and `u64::MAX` and long Unicode target/current-directory paths; assert the progress bar and count retain the same left/right bounds. Use the existing `tree_workers.rs` cancellation tests as action regressions.

- [ ] **Step 2: Run the focused test.** Run `cargo test dialog_layout`. Expected: existing layouts fail at least one of the long-path or stable-bounds checks. If no check fails, improve the test to assert the window's painted frame bounds and the long unbroken-path glyph bounds, not merely the existence of labels.

- [ ] **Step 3: Add common wrapping helpers.** In `src/ui/dialog_layout.rs`, create a `LayoutJob` from the exact string using the UI's resolved body font and text color. Set `job.wrap.max_width` to the available content width, and `job.wrap.break_anywhere = true`; ordinary `.wrap()` alone may let an unbroken path overflow. For tooltip content use `on_hover_ui` on the existing response, `ui.set_max_width(dialog_max_width(ui.ctx().screen_rect().width()) - 16.0)` with nonnegative clamping, and display the complete string with the `LayoutJob`. For tooltips whose wrapped content is taller than the viewport minus 32 px, use a vertically bounded `egui::ScrollArea` inside the tooltip, with a new tooltip-specific ID and no modification to any existing scroll ID. Preserve the full string in the galley job; never slice it to fit the tooltip.

For `path_label`, use at most two wrapped rows for the visible text. Measure candidate strings using `ui.fonts(|fonts| fonts.layout_job(job))`; if the full path needs more than two rows, find the longest prefix/suffix pair on Unicode scalar boundaries that fits two rows and insert `…` between them. Measure after each candidate, so a long single component cannot overflow. Attach `path_tooltip` with the original complete string. Never alter the original `PathBuf`.

For `stable_count_label`, allocate a fixed-width row equal to the dialog content width, set the count text as `{count} entries/directories visited.`, and lay out using the same body font. Reserve enough space for `u64::MAX` by wrapping the text if needed. Keep both the row width and its height fixed across count changes: measure the maximum-count text at the same width, allocate that height for every count, and paint the current count inside it.

- [ ] **Step 4: Bound existing windows.** For each existing `egui::Window` in `src/ui/dialogs.rs`, set its content width using `dialog_max_width(context.screen_rect().width())`, leaving room for window frame margins, and keep it centered. Set explicit maximum width as well as a stable default width; constrain the window to the viewport. Keep the existing `.open(&mut open)`, button order, `open = false`, and action pushes. At 440 px all frame edges must stay within the screen.

Inside scan progress, keep the heading and `X` separated, pass complete `Target: {target}` and `Current directory: {directory}` display strings to `path_label`, and keep the progress bar width constant. Use `stable_count_label` for the count. Keep the existing animated pulse, cancellation message, enable conditions, and `context.request_repaint()`. Wrap the missing-file notice with the same break-anywhere layout. Wrap the unknown-admin hover message with `path_tooltip`. The header target's current response gets the same full-path tooltip; do not change its shortened chip, width, or hit target.

- [ ] **Step 5: Verify actual action semantics.** Simulate pointer press/release over each existing action at all four widths, using the multi-frame technique in `src/ui/tests/results_layout.rs::click_text`. Assert confirmation emits `ConfirmAdminScan`, `ConfirmStandardScan`, or `CancelScanPrompt`; progress `X` and `Cancel` emit exactly `RequestCancellation` while enabled and none after `cancel_requested = true`; the notice emits `DismissMissingFileNotice`. Exercise existing window-close behavior and compare it with `scan_popup_close_maps_to_cancellation_only_when_closed`. Assert rendering or hovering without clicks produces no actions.

- [ ] **Step 6: Run regressions.** Run `cargo test dialog_layout` and `cargo test scan_popup_close_maps_to_cancellation_only_when_closed`. Expected: all pass and no action changes.

---

### Task 3: Full-path and breadcrumb hover tooltips

**Files:**
- Modify: `src/ui/results.rs`
- Modify: `src/ui/tests/dialog_layout.rs`
- Read and retain: `src/ui/tests/results_layout.rs`

**Interfaces:**
- Consume `path_tooltip(response: egui::Response, text: &str) -> egui::Response` from Task 2.
- Preserve all current result responses and their click, double-click, secondary-click, and context-menu use.

- [ ] **Step 1: Add real hover regressions.** Use the existing `results_layout.rs` rendering and pointer-time patterns. At each width create a result whose name and parent contain a long unbroken Unicode component; render both `FolderTree` and `FlatList`. Hover the actual file-name response and, separately, the tree folder breadcrumb and Flat List folder cell (the latter at widths where that column is present). Advance egui time past its tooltip delay through `RawInput.time`, retaining the same context and pointer position across frames.

Assert the tooltip contains the complete path or complete ` > ` chain, its painted frame lies within the screen, and every visible text row is within its clip. Assert the complete tooltip galley text is unchanged, including Unicode; for a tooltip taller than the viewport, assert its content can be scrolled to reveal the end. Include a pointer position near the right screen edge. Verify selection, double-click open, and right-click context-menu behavior still work using the same targets; hover alone must not emit actions.

- [ ] **Step 2: Run the new tests.** Run `cargo test path_tooltip` and confirm that the original unbounded hover text fails the long-path bounds assertion before changing the implementation.

- [ ] **Step 3: Replace only path hover attachments.** In `src/ui/results.rs`, import `super::dialog_layout::path_tooltip`. Replace path-related `.on_hover_text(...)` calls at the tree folder breadcrumb, Flat List parent folder, tree and Flat List file names, and file-type cells with `path_tooltip(existing_response, &complete_display_string)`. Compute the string once at each call site; keep the exact original breadcrumb formatting from `folder_path_breadcrumb`. Do not replace the expand/collapse, byte-count, invalid-date, or menu-help tooltips.

For example, the folder breadcrumb becomes:

```rust
let response = cell_ui
    .allocate_ui_with_layout(
        egui::vec2(name_width, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |name_ui| {
            name_ui.set_min_width(name_width);
            name_ui.add(
                egui::Button::new(breadcrumb)
                    .selected(style.selected)
                    .truncate()
                    .frame(false),
            )
        },
    )
    .inner;
let response = path_tooltip(response, &folder_path_breadcrumb(&node.path));
```

Leave the subsequent `response.clicked()`, selection actions, context menu, cell allocation, tree guides, and grid/scroll IDs unchanged.

- [ ] **Step 4: Run regressions.** Run `cargo test path_tooltip` and `cargo test results_layout`. Expected: the new hover tests and every existing layout/hierarchy/toolbar test pass.

---

### Task 4: Final verification and handoff

**Files:**
- Verify all files changed above; do not change unrelated files.

- [ ] **Step 1: Format and check.** Run `cargo fmt --check`. If formatting fails, run `cargo fmt` once and rerun the check. Expected: no diff reported by the check.

- [ ] **Step 2: Run lint and tests.** Run `cargo clippy --all-targets -- -D warnings`, then `cargo test`. Expected: both exit 0. If `link.exe` or the Windows SDK is unavailable, preserve the exact diagnostic, run `cargo check --tests` and `cargo clippy --all-targets -- -D warnings` if possible, and report which requested runtime checks could not execute. Do not install a toolchain or alter manifests without a missing-tool failure.

- [ ] **Step 3: Check file lengths and diff.** Run:

```powershell
(Get-Content src\ui\dialog_layout.rs).Count
git --no-pager diff --check
git --no-pager status --short
```

Expected: new source module is at most 500 lines, no whitespace errors, and only the intended UI, tests, and approved documentation changes are present alongside pre-existing user files.

- [ ] **Step 4: Review and report.** Confirm tests cover all four widths, each dialog, both views, all path-tooltip sources, changing progress/count, scan cancellation, empty/unscanned/scanning states, and existing pagination/action/scroll regressions. Report exact commands and outcomes. Do not commit implementation changes unless the user approves that workflow.
