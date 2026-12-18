# Filter and Scan Controls Visual Alignment Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restyle Part 2 of the main window (filter bar and scan controls) to match `shiori_desktop_ui_prototype.html` lines 134–300, with no change to application behavior.

**Architecture:** Keep `draw_main`, the `scan_controls` `ScrollArea`, and `draw_split_row` as they are. Change only the drawing of the filter controls and the scan group in `controls.rs`. Add `icons.rs` for three painted icons and `controls_style.rs` for the Part 2 colors, frame, and target-chip helpers. The scan group's natural width is measured in one frame and stored in egui temp memory, and it replaces the fixed 320 px column.

**Tech Stack:** Rust, `eframe`/`egui` 0.31.1, headless `egui::Context::run` tests in `src/ui/tests/`.

## Global Constraints

- Only Part 2 changes: search, `Type`, `Drive`, `Month`, `Clear all filters`, the scan target chip, and the `Scan` button and menu.
- Do not change Part 1 (`draw_top_bar`, `dialogs.rs`), Part 3 (`results.rs`, results toolbar), dialogs, the bottom status bar, or `theme.rs`.
- Keep the `scan_controls` `ScrollArea` ID, its `control_height` bounds, and `auto_shrink([false, true])`.
- Keep `ApplicationAction` values and the `scan_menu_action` mapping unchanged: `SetSearch`, `SetCategory`, `SetDriveFilter`, `SetMonthFilter`, `ClearFilters`, `RequestFullRescan`, `ChooseAll`, `RequestCustomPicker`.
- Keep `ComboBox` widget IDs: use `ComboBox::from_id_salt("Type")` and `from_id_salt("Drive")`, the same salts that `from_label` produces.
- Keep `scan_menu::scan_menu_items` enablement and `scan_controls_disabled()`.
- Target display text and the stored `ScanTarget` are unchanged. Truncation is display-only, and the full path goes in the tooltip.
- Respect file length: `controls.rs` should stay about 300–400 lines. `mod.rs` stays under 800 lines.
- Comment only code that needs clarification.
- Commits use the trailer `Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>`.
- This machine has no Cargo. Steps marked **[Rust machine]** must be run where Rust is installed. Do not claim they passed until they have.

---

## Task 1: Module scaffolding and layout constants

**Files:**
- Modify: `src/ui/mod.rs:47-53` (constants) and `src/ui/mod.rs:16-31` (module declarations)
- Modify: `src/ui/controls.rs:1-8` (imports) and `src/ui/controls.rs:43-47` (split row call)

**Interfaces:**
- Consumes: none.
- Produces:
  - `mod icons;` and `mod controls_style;` in `src/ui/mod.rs`.
  - Constants in `src/ui/mod.rs`: `SCAN_GROUP_DEFAULT_WIDTH: f32 = 320.0` (replaces `SCAN_GROUP_WIDTH`), `SEARCH_MIN_WIDTH: f32 = 165.0`, `SEARCH_MAX_WIDTH: f32 = 235.0`. `FILTER_CONTROLS_RESERVED_WIDTH` stays at 560.0 and is tuned in Task 4 if needed.

- [ ] **Step 1: Confirm there are no other users of `SCAN_GROUP_WIDTH`**

Run (PowerShell):
```powershell
rg -n "SCAN_GROUP_WIDTH" src
```
Expected: matches only in `src/ui/mod.rs:48` and `src/ui/controls.rs:5` and `src/ui/controls.rs:45`.

- [ ] **Step 2: Add module declarations to `src/ui/mod.rs`**

Find the block that starts with `mod app;` and add the two new modules in alphabetical order:

```rust
mod app;
mod controls;
mod controls_style;
mod dialogs;
mod icons;
mod reducer;
mod results;
mod state;
mod workflows;
```

- [ ] **Step 3: Replace the layout constants in `src/ui/mod.rs`**

Replace these lines:

```rust
const SCAN_GROUP_WIDTH: f32 = 320.0;
```
with:
```rust
// Used until the scan group has been measured in a previous frame.
const SCAN_GROUP_DEFAULT_WIDTH: f32 = 320.0;
```

Replace these lines:

```rust
const SEARCH_MIN_WIDTH: f32 = 200.0;
const SEARCH_MAX_WIDTH: f32 = 280.0;
```
with:
```rust
const SEARCH_MIN_WIDTH: f32 = 165.0;
const SEARCH_MAX_WIDTH: f32 = 235.0;
```

- [ ] **Step 4: Update the `use super::{...}` list in `src/ui/controls.rs`**

Replace lines 1–8 of `src/ui/controls.rs` with the following. `ScanMenuAction` and the other existing names are kept. The compiler will flag any names that are now unused:

```rust
use super::{
    category_label, draw_results, draw_results_toolbar, draw_warnings, mode_label, same_path,
    scan_menu, theme, ActiveJob, ApplicationAction, ApplicationState, Category, Mode, RepairAction,
    ScanKind, ScanMenuAction, ScanMenuItem, ScanTarget, ERROR_COLOR,
    FILTER_CONTROLS_RESERVED_WIDTH, SCAN_GROUP_DEFAULT_WIDTH, SEARCH_MAX_WIDTH, SEARCH_MIN_WIDTH,
    SPLIT_ROW_MIN_WIDTH,
};
use super::{controls_style, icons};
```

- [ ] **Step 5: Point the split row at the measured width**

In `draw_scan_filter_bar` in `src/ui/controls.rs`, replace `SCAN_GROUP_WIDTH,` with `scan_group_width(ui),`. The `scan_group_width` helper is added in Task 5. Until then the build fails, which is expected for this task. Do not commit Task 1 alone. Commit it with Task 5.

- [ ] **Step 6: [Rust machine] Check the crate compiles once Tasks 2–5 exist**

Run: `cargo build`
Expected: builds with no errors. Warnings about unused items are expected until Task 5 is finished.

---

## Task 2: Painted icons

**Files:**
- Create: `src/ui/icons.rs`

**Interfaces:**
- Consumes: none.
- Produces (all `pub(super)`):
  - `fn paint_magnifier(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32)`
  - `fn paint_play(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32)`
  - `fn paint_chevron_down(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32)`

Each icon is drawn inside `rect`, centered, using `rect.width().min(rect.height())` as its size.

- [ ] **Step 1: Create `src/ui/icons.rs`**

```rust
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};

pub(super) fn paint_magnifier(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let stroke = Stroke::new(size * 0.12, color);
    let center = rect.center() + egui::vec2(-size * 0.08, -size * 0.08);
    let radius = size * 0.32;
    painter.circle_stroke(center, radius, stroke);
    let handle_start = center + egui::vec2(radius * 0.72, radius * 0.72);
    let handle_end = center + egui::vec2(size * 0.42, size * 0.42);
    painter.line_segment([handle_start, handle_end], stroke);
}

pub(super) fn paint_play(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let center = rect.center();
    let points = vec![
        center + egui::vec2(-size * 0.3, -size * 0.4),
        center + egui::vec2(size * 0.4, 0.0),
        center + egui::vec2(-size * 0.3, size * 0.4),
    ];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

pub(super) fn paint_chevron_down(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let stroke = Stroke::new(size * 0.14, color);
    let center = rect.center();
    let left: Pos2 = center + egui::vec2(-size * 0.35, -size * 0.12);
    let tip: Pos2 = center + egui::vec2(0.0, size * 0.2);
    let right: Pos2 = center + egui::vec2(size * 0.35, -size * 0.12);
    painter.line_segment([left, tip], stroke);
    painter.line_segment([tip, right], stroke);
}
```

- [ ] **Step 2: [Rust machine] Build**

Run: `cargo build`
Expected: the icons module compiles. Unused-function warnings are expected until Tasks 4–5 call these functions.

- [ ] **Step 3: Commit with Task 5** (icons are only used from Task 4 onward; commit once they are used)

---

## Task 3: Part 2 style constants and chip helpers

**Files:**
- Create: `src/ui/controls_style.rs`

**Interfaces:**
- Consumes: `super::ScanTarget` (from `crate::scan_target::ScanTarget`), `super::TARGET_CHIP_MIN_VIEWPORT` is not used. The threshold is defined in this file.
- Produces (all `pub(super)`):
  - Color constants: `SLATE_100`, `SLATE_200`, `SLATE_500`, `SKY_50`, `WHITE` (`egui::Color32`).
  - `const TARGET_CHIP_MIN_VIEWPORT: f32 = 768.0;`
  - `fn target_chip_visible(viewport_width: f32) -> bool`
  - `fn target_chip_text(target: &ScanTarget) -> String` (the full display text, never truncated)
  - `fn scan_group_frame() -> egui::Frame`
  - `fn target_chip_frame() -> egui::Frame`

- [ ] **Step 1: Create `src/ui/controls_style.rs`**

```rust
use egui::{Color32, CornerRadius, Frame, Margin, Stroke};

use crate::scan_target::ScanTarget;

pub(super) const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
pub(super) const SLATE_100: Color32 = Color32::from_rgb(241, 245, 249);
pub(super) const SLATE_200: Color32 = Color32::from_rgb(226, 232, 240);
pub(super) const SLATE_500: Color32 = Color32::from_rgb(100, 116, 139);
pub(super) const SKY_50: Color32 = Color32::from_rgb(240, 249, 255);

// Matches the prototype's Tailwind `md` breakpoint, which hides the target chip below it.
pub(super) const TARGET_CHIP_MIN_VIEWPORT: f32 = 768.0;

pub(super) fn target_chip_visible(viewport_width: f32) -> bool {
    viewport_width >= TARGET_CHIP_MIN_VIEWPORT
}

pub(super) fn target_chip_text(target: &ScanTarget) -> String {
    match target {
        ScanTarget::All => "All available drives".to_owned(),
        ScanTarget::Custom(path) => path.display().to_string(),
    }
}

pub(super) fn scan_group_frame() -> Frame {
    Frame::new()
        .fill(SLATE_100)
        .stroke(Stroke::new(1.0, SLATE_200))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 4))
}

pub(super) fn target_chip_frame() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0, SLATE_200))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 2))
}
```

- [ ] **Step 2: [Rust machine] Build**

Run: `cargo build`
Expected: compiles. If `Margin::symmetric` or `CornerRadius::same` argument types differ in egui 0.31.1, follow the compiler message. `theme.rs` uses `Margin::same(12)` and `CornerRadius::same(8)` in the same way.

- [ ] **Step 3: Commit with Task 5** (see Task 5 Step 7).

---

## Task 4: Filter controls styling and search icon

**Files:**
- Modify: `src/ui/controls.rs` (`draw_filter_controls`, currently about lines 85–200)
- Test: `src/ui/tests/controls_layout.rs` (created here)
- Modify: `src/ui/tests/mod.rs` (add `mod controls_layout;`)

**Interfaces:**
- Consumes: `icons::paint_magnifier`, `controls_style::{SLATE_500, SLATE_100, SLATE_200, WHITE}`, `SEARCH_MIN_WIDTH`, `SEARCH_MAX_WIDTH`, `FILTER_CONTROLS_RESERVED_WIDTH`.
- Produces: no new public API. `draw_filter_controls` keeps its signature.

- [ ] **Step 1: Write the failing label-order test**

Create `src/ui/tests/controls_layout.rs`:

```rust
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
    let drive_value =
        text_position(&output, "All drives").expect("Drive selected value is drawn");
    assert!(drive_label.x < drive_value.x);
}
```

Add to `src/ui/tests/mod.rs`, after `mod header;`:

```rust
mod controls_layout;
```

Note: `initialized_state` and `Mode` come from `tests/mod.rs` through `use super::*`. `draw_main` is `pub(super)` in `controls.rs`, so the test reaches it through `super::super::controls`.

- [ ] **Step 2: [Rust machine] Run the test to verify it fails**

Run: `cargo test filter_labels_sit_left_of_their_controls`
Expected: FAIL. The current `ComboBox::from_label` draws the label to the right of the control, so `Type` is right of `All`, or the `Type` text is not found.

- [ ] **Step 3: Restyle the search field with the magnifier**

In `draw_filter_controls` in `src/ui/controls.rs`, replace the search block:

```rust
        if ui
            .add(
                egui::TextEdit::singleline(&mut search)
                    .desired_width(search_width)
                    .hint_text("Name, extension, or path"),
            )
            .changed()
        {
            actions.push(ApplicationAction::SetSearch(search));
        }
```
with:
```rust
        let search_response = ui.add(
            egui::TextEdit::singleline(&mut search)
                .desired_width(search_width)
                .margin(egui::Margin {
                    left: 26,
                    ..Default::default()
                })
                .hint_text("Name, extension, or path"),
        );
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(search_response.rect.left() + 13.0, search_response.rect.center().y),
            egui::vec2(14.0, 14.0),
        );
        icons::paint_magnifier(ui.painter(), icon_rect, controls_style::SLATE_500);
        if search_response.changed() {
            actions.push(ApplicationAction::SetSearch(search));
        }
```

If `Margin` fields in egui 0.31.1 are not `i8`, let the compiler choose the type.

- [ ] **Step 4: Put labels left of the ComboBoxes with the same IDs**

Replace the `Type` ComboBox header:

```rust
        egui::ComboBox::from_label("Type")
            .selected_text(state.category_filter.map(category_label).unwrap_or("All"))
            .width(78.0)
```
with:
```rust
        ui.label(egui::RichText::new("Type").color(controls_style::SLATE_500));
        egui::ComboBox::from_id_salt("Type")
            .selected_text(state.category_filter.map(category_label).unwrap_or("All"))
            .width(78.0)
```

Replace the `Drive` ComboBox header:

```rust
        egui::ComboBox::from_label("Drive")
            .selected_text(selected_drive)
            .width(84.0)
```
with:
```rust
        ui.label(egui::RichText::new("Drive").color(controls_style::SLATE_500));
        egui::ComboBox::from_id_salt("Drive")
            .selected_text(selected_drive)
            .width(84.0)
```

Before committing, confirm in the egui 0.31.1 source that `from_label(x)` uses the same ID salt as `from_id_salt(x)`. Find the registry copy with `rg -n "fn from_label" ~/.cargo/registry/src` and read the body. If they differ, keep the IDs stable by using the old salt exactly.

- [ ] **Step 5: Month inputs at 56 px and 44 px, label in slate-500**

In the month block of `draw_filter_controls`, change:

- `let month_group_width = label_width + 44.0 + 30.0 + 16.0 + 3.0 * ui.spacing().item_spacing.x;` to
  `let month_group_width = label_width + 56.0 + 44.0 + 16.0 + 3.0 * ui.spacing().item_spacing.x;`
- `.desired_width(44.0)` on the year edit to `.desired_width(56.0)`
- `.desired_width(30.0)` on the month edit to `.desired_width(44.0)`
- `ui.label("Month");` to `ui.label(egui::RichText::new("Month").color(controls_style::SLATE_500));`
- `ui.label("-");` to `ui.label(egui::RichText::new("-").color(controls_style::SLATE_500));`

Update the `label_width` measure to use the same text, `["Month", "-"]`. The measured text is unchanged.

- [ ] **Step 6: Clear button as a white bordered control with a slate-100 hover**

Replace:

```rust
        if ui.button("Clear all filters").clicked() {
            actions.push(ApplicationAction::ClearFilters);
        }
```
with:
```rust
        ui.scope(|ui| {
            let widgets = &mut ui.style_mut().visuals.widgets;
            widgets.inactive.weak_bg_fill = controls_style::WHITE;
            widgets.inactive.bg_stroke = egui::Stroke::new(1.0, controls_style::SLATE_200);
            widgets.hovered.weak_bg_fill = controls_style::SLATE_100;
            widgets.hovered.bg_stroke = egui::Stroke::new(1.0, controls_style::SLATE_200);
            if ui.button("Clear all filters").clicked() {
                actions.push(ApplicationAction::ClearFilters);
            }
        });
```

`ui.scope` restores the style when it ends, so the change does not leak to other controls.

- [ ] **Step 7: [Rust machine] Run the label test to verify it passes**

Run: `cargo test filter_labels_sit_left_of_their_controls`
Expected: PASS.

- [ ] **Step 8: [Rust machine] Run the whole UI test set**

Run: `cargo test --lib ui::`
Expected: PASS. The existing header tests still pass, which confirms Part 1 is untouched.

- [ ] **Step 9: Commit with Task 5**

---

## Task 5: Scan group frame, target chip, Scan button, and measured width

**Files:**
- Modify: `src/ui/controls.rs` (`draw_scan_group`, `draw_scan_filter_bar`, and new helper `scan_group_width`)
- Test: `src/ui/tests/controls_layout.rs` (add two tests)

**Interfaces:**
- Consumes: `controls_style::{scan_group_frame, target_chip_frame, target_chip_text, target_chip_visible, WHITE}`, `icons::{paint_play, paint_chevron_down}`, `theme::primary_scope`, `scan_menu::scan_menu_items`, `SCAN_GROUP_DEFAULT_WIDTH`.
- Produces:
  - `fn scan_group_width(ui: &egui::Ui) -> f32` in `controls.rs`. It reads the last measured width from temp memory and falls back to `SCAN_GROUP_DEFAULT_WIDTH`.
  - `draw_scan_group` stores the measured width under `SCAN_GROUP_WIDTH_ID`.

- [ ] **Step 1: Write the failing chip-visibility test**

Append to `src/ui/tests/controls_layout.rs`:

```rust
fn count_text(output: &egui::FullOutput, text: &str) -> usize {
    text_positions(output, text).len()
}

#[test]
fn target_chip_is_hidden_below_768_and_shown_at_or_above() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::SetScanTarget(ScanTarget::Custom(
        PathBuf::from(r"C:\Photos\Summer"),
    )));

    // Warm up one frame so the measured scan group width is stored.
    render(&context, &state, 1280.0, vec![]);
    let (wide, _) = render(&context, &state, 1280.0, vec![]);
    let (narrow, _) = render(&context, &state, 440.0, vec![]);

    assert!(
        count_text(&wide, r"C:\Photos\Summer") > count_text(&narrow, r"C:\Photos\Summer"),
        "the wide layout should draw the target chip in addition to the header"
    );
}
```

Note: `SetScanTarget` may have a different name in `ApplicationAction`. Find the variant that sets `scan_target` in `src/ui/state.rs` or `reducer.rs` and use it. Keep the test's intent: a custom target path is visible as a chip only at wide widths.

- [ ] **Step 2: [Rust machine] Run it to verify it fails**

Run: `cargo test target_chip_is_hidden_below_768_and_shown_at_or_above`
Expected: FAIL, because the current scan group draws the target as a plain label at every width, so the counts are equal.

- [ ] **Step 3: Add the measured-width helpers in `controls.rs`**

Add these functions near `draw_scan_group`:

```rust
fn scan_group_width_id() -> egui::Id {
    egui::Id::new("scan_group_natural_width")
}

fn scan_group_width(ui: &egui::Ui) -> f32 {
    ui.ctx()
        .data(|data| data.get_temp::<f32>(scan_group_width_id()))
        .unwrap_or(SCAN_GROUP_DEFAULT_WIDTH)
}
```

Update the import of `SCAN_GROUP_DEFAULT_WIDTH` (done in Task 1).

- [ ] **Step 4: Replace `draw_scan_group`**

Replace the whole current `draw_scan_group` function with:

```rust
fn draw_scan_group(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let target_text = controls_style::target_chip_text(&state.scan_target);
    let frame_response = controls_style::scan_group_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            if controls_style::target_chip_visible(ui.ctx().screen_rect().width()) {
                controls_style::target_chip_frame().show(ui, |ui| {
                    ui.add_sized(
                        [153.0, ui.spacing().interact_size.y],
                        egui::Label::new(
                            egui::RichText::new(target_text.as_str())
                                .font(egui::FontId::monospace(11.0)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(target_text.as_str());
                });
            }

            theme::primary_scope(ui, |ui| {
                let items =
                    scan_menu::scan_menu_items(&state.scan_target, state.scan_controls_disabled());
                ui.add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = egui::vec2(30.0, 5.0);
                        let button = ui.menu_button("Scan", |ui| {
                            ui.set_min_width(288.0);
                            for item in &items {
                                if draw_scan_menu_item(ui, item) {
                                    actions.push(scan_menu_action(item.action));
                                    ui.close_menu();
                                }
                            }
                        });
                        let rect = button.response.rect;
                        let play_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 14.0, rect.center().y),
                            egui::vec2(12.0, 12.0),
                        );
                        let chevron_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            egui::vec2(10.0, 10.0),
                        );
                        icons::paint_play(ui.painter(), play_rect, controls_style::WHITE);
                        icons::paint_chevron_down(
                            ui.painter(),
                            chevron_rect,
                            controls_style::WHITE,
                        );
                    });
                });
            });
        });
    });
    ui.ctx().data_mut(|data| {
        data.insert_temp(scan_group_width_id(), frame_response.response.rect.width());
    });
}
```

Notes for the implementer:

- The chip is shown only when `target_chip_visible` is true, which uses the viewport width. The chip tooltip always holds the full text from `target_chip_text`.
- The chip text uses `Label::truncate()`. Only the display is shortened; `state.scan_target` is not changed.
- `ui.menu_button("Scan", ...)` replaces the old `"Scan ▾"` label. The chevron is painted, not typed.
- `primary_scope` sets the foreground to white, so the painted icons use `WHITE`.
- Menu items and `scan_menu_action` are unchanged.
- The first frame uses the default width. A later frame corrects it. Do not add a second frame loop to hide this.

- [ ] **Step 5: [Rust machine] Run the chip test to verify it passes**

Run: `cargo test target_chip_is_hidden_below_768_and_shown_at_or_above`
Expected: PASS.

- [ ] **Step 6: Add a test that the scan group width is measured**

Append to `src/ui/tests/controls_layout.rs`:

```rust
#[test]
fn scan_group_width_is_measured_not_fixed_at_320() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    render(&context, &state, 1280.0, vec![]);
    let stored = context.data(|data| {
        data.get_temp::<f32>(egui::Id::new("scan_group_natural_width"))
    });
    let width = stored.expect("the scan group stores its measured width");
    assert!(width > 0.0 && width < 320.0, "measured width was {width}");
}
```

Note: `scan_group_width_id()` in `controls.rs` uses the same string, so this checks the stored value without exposing private helpers. Confirm the width is below 320 in the Rust run. If the chip and button are wider than 320 px, change the test's expected bound to match the measured value and note why.

- [ ] **Step 7: [Rust machine] Run the tests and then commit Tasks 2–5 together**

Run: `cargo test filter_labels target_chip scan_group_width`
Expected: PASS for all three.

```bash
git add src/ui/icons.rs src/ui/controls_style.rs src/ui/controls.rs src/ui/mod.rs src/ui/tests/mod.rs src/ui/tests/controls_layout.rs
git commit -m "Restyle filter and scan controls to match prototype

Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

## Task 6: Menu width and item styling

**Files:**
- Modify: `src/ui/controls.rs` (`draw_scan_menu_item`)
- Test: none. Menus only open on click, and the spec does not require a headless menu test. The visual checklist covers this.

**Interfaces:**
- Consumes: `controls_style::{SKY_50, SLATE_500}`.
- Produces: `draw_scan_menu_item` keeps its signature `(ui: &mut egui::Ui, item: &ScanMenuItem) -> bool`.

- [ ] **Step 1: Replace `draw_scan_menu_item`**

Replace the current function with:

```rust
fn draw_scan_menu_item(ui: &mut egui::Ui, item: &ScanMenuItem) -> bool {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &item.title,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(14.0),
            color: egui::Color32::from_rgb(15, 23, 42),
            ..Default::default()
        },
    );
    if let Some(hint) = &item.hint {
        job.append(
            &format!("\n{hint}"),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(12.0),
                color: controls_style::SLATE_500,
                ..Default::default()
            },
        );
    }
    let response = ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        widgets.hovered.weak_bg_fill = controls_style::SKY_50;
        widgets.hovered.bg_fill = controls_style::SKY_50;
        ui.add_enabled(
            item.enabled,
            egui::Button::new(job)
                .min_size(egui::vec2(272.0, 36.0))
                .wrap(),
        )
    });
    let response = response.inner;
    if let Some(hint) = &item.hint {
        response.clone().on_hover_text(hint);
    }
    response.clicked()
}
```

Notes:

- The title is set to a bold weight only if egui has a bold font. Otherwise it uses the default weight. Call this out in the visual check.
- `item.title` and `item.hint` are unchanged. The `ScanMenuItem` from `scan_menu.rs` is not changed.
- The menu width is set to 288 px in Task 5, Step 4. The button width is 272 px to leave room for the menu's inner margin.

- [ ] **Step 2: [Rust machine] Build and run the existing scan menu tests**

Run: `cargo test scan_menu`
Expected: PASS. The `scan_menu` tests check the item model, which is unchanged.

- [ ] **Step 3: Commit**

```bash
git add src/ui/controls.rs
git commit -m "Style scan menu items to match prototype

Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

## Task 7: Clear-all action test and full validation

**Files:**
- Modify: `src/ui/tests/controls_layout.rs` (add one click test)

**Interfaces:**
- Consumes: `ApplicationAction::ClearFilters`, the `render` helper from Task 4.
- Produces: none.

- [ ] **Step 1: Write the click test**

Append to `src/ui/tests/controls_layout.rs`:

```rust
#[test]
fn clear_all_filters_still_emits_clear_action() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    let (layout, _) = render(&context, &state, 1280.0, vec![]);
    let label = text_position(&layout, "Clear all filters")
        .expect("Clear all filters button text is drawn");
    let point = label + egui::vec2(6.0, 6.0);

    let click = vec![
        egui::Event::PointerMoved(point),
        egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    let (_, actions) = render(&context, &state, 1280.0, click);
    assert!(actions
        .iter()
        .any(|action| matches!(action, ApplicationAction::ClearFilters)));
}
```

Note: egui may need a second frame to register the click after hover. If the action is not emitted, run `render` again with the same click events, or add a warm-up `render` with `PointerMoved` only before the click. Do not weaken the assertion.

- [ ] **Step 2: [Rust machine] Run it**

Run: `cargo test clear_all_filters_still_emits_clear_action`
Expected: PASS.

- [ ] **Step 3: [Rust machine] Full validation**

Run each of these and confirm the output:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: `fmt` prints nothing, `clippy` reports no warnings, and `cargo test` passes. If the `include!` test fragments (`setup_scan.rs`, `query_repair.rs`, `targets_actions.rs`, `tree_workers.rs`) are touched, also run `rustfmt --check` on each of them. This plan does not touch them.

- [ ] **Step 4: Commit**

```bash
git add src/ui/tests/controls_layout.rs
git commit -m "Test clear-all action from restyled filter bar

Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

## Task 8: Visual check on a Rust machine

This task has no code. Run the app and compare it with `shiori_desktop_ui_prototype.html` in a browser at the same width.

- [ ] **Step 1: Run the app at 1280 px wide and check:**
  - `Type`, `Drive`, and `Month` labels are to the left of their controls, in slate grey.
  - The search field is 165–235 px wide and has a magnifier at its left. The placeholder is `Name, extension, or path`.
  - `Month` shows a 56 px YYYY box, a `-`, and a 44 px MM box.
  - `Clear all filters` is a white, bordered button, and turns slate-100 on hover.
  - The scan group is a slate-100 rounded frame with a slate-200 border.
  - The target chip is monospace, in a white box, and is at most 165 px wide. Hovering it shows the full path.
  - The `Scan` button is sky-600 with a play icon on the left and a chevron on the right. Hover is sky-700.
  - Opening `Scan` gives a menu about 288 px wide, with a bold-looking title and a grey hint line. Hover is sky-50.
  - Part 1 (header) and Part 3 (`Folder Tree` / `Flat List`) look the same as before.

- [ ] **Step 2: Run the app at 440 px wide and check:**
  - The filter rows stack. The labels still sit to the left of their controls.
  - The target chip is hidden. The header still shows the target.
  - Nothing overlaps or is clipped horizontally. The filter area scrolls inside its `ScrollArea`.
  - The month error message appears below the controls when the month is invalid.

- [ ] **Step 3: Check behavior is unchanged**
  - Typing in search filters results. Changing `Type` and `Drive` filters results. Month input validates.
  - `Clear all filters` resets the filters.
  - `Scan` menu items start the same scans as before: rescan, all drives, and choose a folder.
  - `Scan` is disabled while a scan is running, and the menu items are disabled too.

---

## Self-Review

**Spec coverage:**
- Labels left of controls, `from_id_salt` IDs: Task 4, Steps 1, 4, 5.
- Search 165–235 px with magnifier: Task 1 Step 3, Task 4 Step 3.
- Month 56 px and 44 px: Task 4 Step 5.
- `Clear all filters` styling: Task 4 Step 6.
- Scan group frame, natural width measured from the previous frame: Task 5, Steps 3–4.
- Target chip monospace 11 px, 165 px, hidden below 768 px, full-path tooltip: Task 3 and Task 5, Step 4.
- Scan button with painted play and chevron, `primary_scope` kept: Task 5, Step 4.
- Menu 288 px, title and hint, `sky-50` hover, same enablement and actions: Task 5 Step 4 and Task 6.
- Icons in `src/ui/icons.rs`, painted: Task 2.
- Tests for label order, chip visibility, measured width, and the clear action: Tasks 4, 5, 7.
- Validation checklist for a Rust machine: Task 7 Step 3 and Task 8.
- Out-of-scope parts (Part 1, Part 3, dialogs, theme): not touched. The Part 1 header icon is not moved.

**Items the spec did not list:** `src/ui/controls_style.rs` is an added file. It holds the Part 2 colors and frames so that `controls.rs` stays within the length budget.

**Placeholder scan:** No TBD or TODO. Places where egui 0.31.1 may differ from the code are marked with "if ... the compiler will tell you" or "confirm in the source". Those are checks, not gaps.

**Type consistency:**
- `icons::paint_magnifier`, `paint_play`, `paint_chevron_down` all take `(&Painter, Rect, Color32)`. Used the same way in Tasks 4 and 5.
- `controls_style::{SLATE_100, SLATE_200, SLATE_500, SKY_50, WHITE}` are `pub(super) const Color32`. Used the same way in Tasks 4–6.
- `target_chip_text(&ScanTarget) -> String`, `target_chip_visible(f32) -> bool`, `scan_group_frame()`/`target_chip_frame() -> Frame`. Used the same way in Task 5.
- `scan_group_width(&Ui) -> f32` and `SCAN_GROUP_DEFAULT_WIDTH` are used in Task 1 and defined in Task 5. Consistent.
- `scan_group_width_id()` and the test's raw `"scan_group_natural_width"` string must stay in sync. The test is written to match.

**Open items to confirm on the Rust machine:**
- `ComboBox::from_label(x)` and `from_id_salt(x)` produce the same ID in egui 0.31.1 (Task 4 Step 4).
- `Margin` field types and `Margin::symmetric` / `CornerRadius::same` argument types (Tasks 3 and 4).
- The name of the scan-target `ApplicationAction` variant used in the chip test (Task 5 Step 1).
- Whether the first-frame default width is acceptable, given that the group corrects itself on the next frame.

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-12-18-filter-scan-controls.md`. Two execution options:

1. **Subagent-Driven (recommended):** a fresh subagent per task, with review between tasks.
2. **Inline Execution:** execute tasks in this session with `executing-plans`, in batches with checkpoints.

Note that this machine has no Cargo, so the steps marked **[Rust machine]** cannot run here. The code steps can still be written here, and the Rust-machine steps need to be run on a machine with Rust installed.

Which approach?
