# Filter and Scan Controls Spacing and Input Borders Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tighten the spacing, add crisp input borders to the search box and the `YYYY` / `MM` month inputs, keep the search placeholder fully visible, and add clear separation above the folder-scope strip in Part 2 of the Shiori egui UI, matching `shiori_desktop_ui_prototype.html`.

**Architecture:** Shared input styling lives in `src/ui/controls_style.rs` as one `input_frame()` helper used by the search box and both month inputs. Spacing constants live in the same file. `src/ui/controls.rs` changes only inside `draw_filter_controls` (search width, month block, group spacing) and `draw_scan_filter_bar` (gap before the folder strip). The scan group already renders as a plain `Scan` button with no frame or chip, so its code is kept and only covered by a test. Headless `egui` layout tests in `src/ui/tests/controls_layout.rs` check the placeholder fit at 1280, 900, and 440 px. The HTML prototype is updated last to match.

**Tech Stack:** Rust, `eframe`/`egui` 0.31 (immediate-mode UI; layout tests run `egui::Context::run` headlessly), Tailwind-based HTML prototype.

**Verification environment:** This machine cannot link Rust binaries (`link.exe` is missing), so `cargo check`, `cargo test`, and `cargo clippy` only run on a machine with Rust and MSVC Build Tools. Where a step says "Run", run it on that machine. `cargo fmt --check` runs here.

## Global Constraints

- Do not change business logic, filter state or matching, `ApplicationAction` variants, the `ComboBox` ID salts `"Type"` and `"Drive"`, `scan_menu_action`, or `scan_controls_disabled()`.
- Do not change Part 1 (header), Part 3 (`results.rs`, Folder Tree / Flat List), dialogs, `theme.rs`, or the `scan_controls` ScrollArea ID and height bounds.
- Keep `src/ui/controls.rs` under about 400 lines. Keep comments to the minimum needed for clarity.
- Commit trailer on every commit: `Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>`.

---

## File Structure

| File | Responsibility | Change |
| --- | --- | --- |
| `src/ui/controls_style.rs` | Colours, spacing constants, the shared input frame | Add `SLATE_300`, `YEAR_INPUT_WIDTH`, `MONTH_INPUT_WIDTH`, `GROUP_GAP`, `FIELD_GAP`, `ROW_GAP`, `SECTION_GAP`. Rename `search_frame` to `input_frame` with a `SLATE_300` border. |
| `src/ui/controls.rs` | Part 2 layout | Use `input_frame`; framed month inputs; group spacing; gap before the folder strip. |
| `src/ui/mod.rs` | Layout constants | `SEARCH_MIN_WIDTH` raised so the placeholder fits. |
| `src/ui/tests/controls_layout.rs` | Headless layout tests | Placeholder-fit test at 1280, 900, 440 px; scan-width bound test. |
| `shiori_desktop_ui_prototype.html` | Visual reference | Match borders, the gap above the folder strip, and the plain Scan button. |

---

### Task 1: Shared input frame with a slate-300 border

**Files:**
- Modify: `src/ui/controls_style.rs` (whole file is short; full content below)
- Modify: `src/ui/controls.rs` (one call site, `search_frame()` in `draw_filter_controls`)

**Interfaces:**
- Consumes: nothing new.
- Produces: `controls_style::input_frame() -> egui::Frame` (replaces `search_frame`); `controls_style::SLATE_300: Color32`; `controls_style::SEARCH_PADDING_X: i8` (unchanged).

- [ ] **Step 1: Replace `src/ui/controls_style.rs` with the shared frame and constants**

```rust
use egui::{Color32, CornerRadius, Frame, Margin, Stroke};

pub(super) const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
pub(super) const SLATE_100: Color32 = Color32::from_rgb(241, 245, 249);
pub(super) const SLATE_200: Color32 = Color32::from_rgb(226, 232, 240);
pub(super) const SLATE_300: Color32 = Color32::from_rgb(203, 213, 225);
pub(super) const SLATE_500: Color32 = Color32::from_rgb(100, 116, 139);
pub(super) const SKY_50: Color32 = Color32::from_rgb(240, 249, 255);

pub(super) const SEARCH_PADDING_X: i8 = 8;
pub(super) const YEAR_INPUT_WIDTH: f32 = 46.0;
pub(super) const MONTH_INPUT_WIDTH: f32 = 30.0;

// Gap between filter groups and wrapped rows.
pub(super) const GROUP_GAP: f32 = 8.0;
// Gap between the parts inside one group, such as a label and its control.
pub(super) const FIELD_GAP: f32 = 6.0;
// Gap between the filter/scan row and the folder-scope strip.
pub(super) const SECTION_GAP: f32 = 8.0;

// Shared frame for every text input in Part 2: search, year, and month.
pub(super) fn input_frame() -> Frame {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0_f32, SLATE_300))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(SEARCH_PADDING_X, 2))
}
```

- [ ] **Step 2: Update the search call site in `src/ui/controls.rs`**

In `draw_filter_controls`, replace:

```rust
        let search_response = controls_style::search_frame()
```

with:

```rust
        let search_response = controls_style::input_frame()
```

- [ ] **Step 3: Check formatting**

Run: `cargo fmt --check`
Expected: no output and exit code 0.

- [ ] **Step 4: Compile (MSVC machine)**

Run: `cargo check --all-targets`
Expected: finishes with no errors. Warnings about unused constants are fine until later tasks use them.

- [ ] **Step 5: Commit**

```bash
git add src/ui/controls_style.rs src/ui/controls.rs
git commit -m "style: share a slate-300 input frame across the filter bar" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 2: Keep the search placeholder fully visible at 1280, 900, and 440 px

**Files:**
- Test: `src/ui/tests/controls_layout.rs`
- Modify: `src/ui/mod.rs:53` (`SEARCH_MIN_WIDTH`)

**Interfaces:**
- Consumes: `controls_style::input_frame()` from Task 1.
- Produces: test helper `input_frame_rects(output) -> Vec<egui::Rect>` and `placeholder_right_edge(output, text) -> Option<f32>`, both private to the test module.

- [ ] **Step 1: Add the failing test and helpers to `src/ui/tests/controls_layout.rs`**

Append this code at the end of the file:

```rust
const SEARCH_PLACEHOLDER: &str = "Name, extension, or path";

fn input_frame_rects(output: &egui::FullOutput) -> Vec<egui::Rect> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape)
                if shape.fill == controls_style::WHITE
                    && shape.stroke.color == controls_style::SLATE_300 =>
            {
                Some(shape.rect)
            }
            _ => None,
        })
        .collect()
}

fn placeholder_right_edge(output: &egui::FullOutput, text: &str) -> Option<f32> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => {
                Some(shape.pos.x + shape.galley.rect.width())
            }
            _ => None,
        })
        .next()
}

#[test]
fn search_placeholder_fits_inside_its_frame_at_each_width() {
    for width in [1280.0_f32, 900.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);

        let (output, _) = render(&context, &state, width, vec![]);
        let search_frame = input_frame_rects(&output)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("search frame is drawn at width {width}"));
        let right = placeholder_right_edge(&output, SEARCH_PLACEHOLDER)
            .unwrap_or_else(|| panic!("placeholder is drawn at width {width}"));
        assert!(
            right <= search_frame.right(),
            "placeholder ends at {right} but the search frame ends at {} (width {width})",
            search_frame.right()
        );
    }
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test search_placeholder_fits_inside_its_frame_at_each_width`
Expected: FAIL at width 440 (the frame is narrower than the placeholder). If it passes, keep the current constant and skip Step 3.

- [ ] **Step 3: Raise the minimum search width in `src/ui/mod.rs`**

Change line 53:

```rust
const SEARCH_MIN_WIDTH: f32 = 165.0;
```

to:

```rust
const SEARCH_MIN_WIDTH: f32 = 200.0;
```

If the test still fails at 440 px, raise the value in steps of 5 until it passes. Keep the smallest value that passes.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test search_placeholder_fits_inside_its_frame_at_each_width`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/ui/mod.rs src/ui/tests/controls_layout.rs
git commit -m "fix: keep the search placeholder inside its frame at narrow widths" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 3: Framed `YYYY` and `MM` inputs in a non-wrapping month group

**Files:**
- Modify: `src/ui/controls.rs` (the Month block inside `draw_filter_controls`, the `label_width` block through the `actions.push(ApplicationAction::SetMonthFilter …)` block)

**Interfaces:**
- Consumes: `controls_style::input_frame()`, `YEAR_INPUT_WIDTH`, `MONTH_INPUT_WIDTH`, `FIELD_GAP` from Task 1.
- Produces: nothing new. `ApplicationAction::SetMonthFilter { year, month }` is unchanged.

- [ ] **Step 1: Replace the hand-measured month block**

In `draw_filter_controls`, delete the whole `let label_width: f32 = …` statement, the `// The two text edits each have margin …` comment, and the `let month_group_width = …` statement. Then replace the `allocate_ui_with_layout(…)` call with this:

```rust
        let (year_changed, month_changed) = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
                ui.label(egui::RichText::new("Month").color(controls_style::SLATE_500));
                let year_changed = controls_style::input_frame()
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut year)
                                .frame(false)
                                .margin(egui::Margin::ZERO)
                                .desired_width(controls_style::YEAR_INPUT_WIDTH)
                                .hint_text("YYYY"),
                        )
                    })
                    .inner
                    .changed();
                ui.label(egui::RichText::new("-").color(controls_style::SLATE_500));
                let month_changed = controls_style::input_frame()
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut month)
                                .frame(false)
                                .margin(egui::Margin::ZERO)
                                .desired_width(controls_style::MONTH_INPUT_WIDTH)
                                .hint_text("MM"),
                        )
                    })
                    .inner
                    .changed();
                (year_changed, month_changed)
            })
            .inner;
```

Leave the `if year_changed || month_changed { … }` block below it unchanged.

- [ ] **Step 2: Check formatting and compile (MSVC machine)**

Run: `cargo fmt --check`
Expected: exit code 0. If it reports differences, run `cargo fmt` and review the diff.

Run: `cargo check --all-targets`
Expected: no errors. The `FontSelection` and `WidgetText` paths are no longer used here, which is fine.

- [ ] **Step 3: Run the existing layout tests**

Run: `cargo test controls_layout`
Expected: all tests PASS, including `filter_labels_sit_left_of_their_controls`.

- [ ] **Step 4: Commit**

```bash
git add src/ui/controls.rs
git commit -m "style: frame the month inputs and keep the month group together" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 4: Group spacing and the gap above the folder-scope strip

**Files:**
- Modify: `src/ui/controls.rs` (`draw_scan_filter_bar`, and the opening of `draw_filter_controls`'s `ui.horizontal_wrapped` closure, plus the Type and Drive labels and combos)

**Interfaces:**
- Consumes: `GROUP_GAP`, `FIELD_GAP`, `SECTION_GAP` from Task 1.
- Produces: nothing new.

- [ ] **Step 1: Add the gap before the folder strip**

In `draw_scan_filter_bar`, after the `draw_split_row(…);` call and before `draw_folder_scope_strip(ui, state, actions);`, insert:

```rust
    ui.add_space(controls_style::SECTION_GAP);
```

- [ ] **Step 2: Set wrapped-row spacing for the filter controls**

In `draw_filter_controls`, the first statement inside `ui.horizontal_wrapped(|ui| {` should be:

```rust
        ui.spacing_mut().item_spacing = egui::vec2(controls_style::GROUP_GAP, controls_style::GROUP_GAP);
```

`cargo fmt` will wrap this line.

- [ ] **Step 3: Group the Type label and combo**

Replace the two statements `ui.label(egui::RichText::new("Type")…);` and `egui::ComboBox::from_id_salt("Type")…` so that they sit inside one `ui.horizontal` block with the field gap. Keep the ComboBox body unchanged:

```rust
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP;
            ui.label(egui::RichText::new("Type").color(controls_style::SLATE_500));
            egui::ComboBox::from_id_salt("Type")
                .selected_text(state.category_filter.map(category_label).unwrap_or("All"))
                .width(78.0)
                .show_ui(ui, |ui| {
                    // existing body, unchanged
                });
        });
```

Copy the existing `show_ui` closure body exactly as it is now.

- [ ] **Step 4: Group the Drive label and combo the same way**

Apply the same wrapping to `ui.label(…"Drive"…)` and `egui::ComboBox::from_id_salt("Drive")…`. Keep the ID salt `"Drive"`, the width 84.0, and the existing closure body.

- [ ] **Step 5: Verify**

Run: `cargo fmt --check`
Expected: exit code 0.

Run: `cargo test controls_layout`
Expected: all tests PASS.

- [ ] **Step 6: Commit**

```bash
git add src/ui/controls.rs
git commit -m "style: tighten filter group spacing and separate the folder strip" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 5: Test that the scan group measures only the Scan button

**Files:**
- Test: `src/ui/tests/controls_layout.rs`

**Interfaces:**
- Consumes: the existing `scan_group_natural_width` temp-data key written by `draw_scan_group`.
- Produces: nothing new.

- [ ] **Step 1: Strengthen the existing measurement test**

In `src/ui/tests/controls_layout.rs`, in `scan_group_width_is_measured_for_the_next_frame`, after `assert!(width > 0.0, "measured width was {width}");`, add:

```rust
    assert!(
        width < 200.0,
        "the scan group should measure only the Scan button, got {width}"
    );
```

- [ ] **Step 2: Run the test**

Run: `cargo test scan_group_width_is_measured_for_the_next_frame`
Expected: PASS. If it fails with a width near or above 200, the group is measuring extra space. Fix it in `draw_scan_group` by measuring the inner `ui.horizontal` response, not the outer one, and rerun.

- [ ] **Step 3: Commit**

```bash
git add src/ui/tests/controls_layout.rs
git commit -m "test: assert the scan group measures only the Scan button" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 6: Match the HTML prototype

**Files:**
- Modify: `shiori_desktop_ui_prototype.html` (Part 2 markup, roughly lines 173–290, and the responsive comment near line 68–110)

**Interfaces:**
- Consumes: the design decisions from the approved design (plain Scan button, slate-300 input borders, 8 px group and section gaps, 6 px field gap).
- Produces: nothing new.

- [ ] **Step 1: Find the Part 2 markup and the stale references**

Run: `git grep -n -i "target\|scan-group\|320px\|YYYY\|placeholder=\"MM\"\|Name, extension" -- shiori_desktop_ui_prototype.html`
Expected: lines for the target chip, the scan-group frame, the "320px" comment, the YYYY and MM inputs, and the search input.

- [ ] **Step 2: Remove the target chip and scan-group frame**

Keep the `Scan` menu button. Remove the target chip element (the element that is `hidden md:inline-flex`) and the outer wrapper that gives the Scan group a rounded slate-100 frame. The button stays in the same row, with no wrapper.

- [ ] **Step 3: Give the search input, `YYYY`, and `MM` the same border**

On the search wrapper and on the `YYYY` and `MM` inputs, use the classes `border border-slate-300 rounded-md bg-white px-2 py-0.5` (`rounded-md` is 6 px to match `CornerRadius::same(6)`). Remove any placeholder-only grey styling that makes the inputs look like floating text.

- [ ] **Step 4: Set the group and section gaps**

Set the filter row to `flex flex-wrap items-center gap-2` (8 px). Set each group (`Type` + select, `Drive` + select, `Month` + `YYYY - MM`) to `flex items-center gap-1.5` (6 px). Add `mt-2` (8 px) to the folder-scope row that holds `AZ104`, `Use selected folder`, `Open folder`, and `Clear folder`.

- [ ] **Step 5: Fix the stale comment**

Change the "320px" comment near the Scan group to "120px", to match `SCAN_GROUP_DEFAULT_WIDTH` in `src/ui/mod.rs`. Also update the comment so it no longer mentions the target chip.

- [ ] **Step 6: Check the result in a browser**

Open `shiori_desktop_ui_prototype.html` in a browser and check it at widths of about 1280, 900, and 440 px. Confirm that the search placeholder is fully visible, that `YYYY` and `MM` have borders, that the Scan button has no outer frame, and that there is a clear gap above the folder-scope row.

- [ ] **Step 7: Commit**

```bash
git add shiori_desktop_ui_prototype.html
git commit -m "docs: align the desktop UI prototype with the filter bar spacing" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 7: Full verification on a Rust machine

**Files:** none changed.

- [ ] **Step 1: Format check**

Run: `cargo fmt --check`
Expected: exit code 0.

- [ ] **Step 2: Clippy**

Run: `cargo clippy --all-targets -- -D warnings`
Expected: no warnings or errors.

- [ ] **Step 3: Tests**

Run: `cargo test`
Expected: all tests PASS.

- [ ] **Step 4: Visual checklist**

Run the app with `cargo run` and check the filter bar at window widths of about 1280, 900, and 440 px:

- [ ] Search placeholder `Name, extension, or path` is fully visible and never clipped.
- [ ] Search, `YYYY`, and `MM` have the same light border and white fill.
- [ ] `Month` stays grouped as `Month YYYY - MM` and never splits across lines.
- [ ] `Type` and `Drive` labels sit left of their combo boxes with even spacing.
- [ ] `Clear all filters` stays on one line.
- [ ] The `Scan` button has no outer frame and no path chip.
- [ ] At widths below 760 px, the Scan button sits on its own row, left-aligned.
- [ ] There is a visible gap between the filter/scan row and the `Use selected folder` / `Open folder` / `Clear folder` row.
- [ ] Hovering the folder label shows the full path.

---

## Self-Review

- **Spec coverage:** Plain Scan button and no frame (Tasks 4–6, plus the existing scan group code). Search placeholder visible at 1280, 900, and 440 px (Task 2). Framed `YYYY` and `MM` (Task 3). Group spacing of 8 px between groups and 6 px within groups (Tasks 1 and 4). Gap above the folder strip (Task 4). Scan group measurement (Task 5). Prototype (Task 6). Invariants (Global Constraints) are covered by the restricted file list.
- **Placeholder scan:** The `SEARCH_MIN_WIDTH` value in Task 2 is verified by a test and given a step-down rule. Task 4 Step 3 and Step 4 say to keep the existing ComboBox body; that body is in the current file and is not repeated. Task 6 locates the HTML by grep because the prototype line numbers can shift.
- **Type consistency:** `input_frame`, `SLATE_300`, `YEAR_INPUT_WIDTH`, `MONTH_INPUT_WIDTH`, `GROUP_GAP`, `FIELD_GAP`, and `SECTION_GAP` are defined in Task 1 and used in Tasks 2–4. `search_frame` is removed in Task 1, so no call site should still use it.

---

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-12-18-filter-scan-controls-spacing.md`. Two execution options:

1. **Subagent-Driven (recommended):** a fresh subagent per task, with review between tasks.
2. **Inline Execution:** run the tasks in this session with checkpoints.

Both options need the MSVC machine for the cargo steps. Only the `cargo fmt` and git steps can run here.
