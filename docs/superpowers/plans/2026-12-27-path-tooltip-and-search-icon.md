# Path Tooltip and Search Icon Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show one complete, hover-only path tooltip without squeezing adjacent controls, and align the search magnifier inside its reserved space.

**Architecture:** Keep existing widget and action identities. Fix the shared tooltip's tall-content transition and prevent egui's automatic elided-label tooltip from competing with the application's full-path tooltip. Position the magnifier inside the existing text edit's left margin rather than adding an ID-consuming widget.

**Tech Stack:** Rust, egui/eframe 0.31.1, Cargo.

## Global Constraints

- Underlying actions, widget IDs, and state logic must not change.
- Both scan-target chips remain; each has one full-path tooltip.
- Tall path tooltips remain scrollable while hovered; full Unicode text must remain available.
- Keep inline paths compact; do not expand neighboring controls.
- Preserve `path_label` / `path_preview`'s compact two-row middle-ellipsis layout.
- Do not add dependencies.
- Keep original actionable `PathBuf` values; display strings must not replace them.

**Existing spec:** `docs/superpowers/specs/2026-12-27-path-tooltip-and-search-icon-design.md`. Its test paths should read `src/ui/tests/path_tooltip.rs` and `src/ui/tests/controls_layout.rs`. Its separate icon-slot layout would consume an automatic widget ID, so this plan uses the existing text edit margin as the slot instead. The spec also omits egui's automatic tooltip on an elided `Label`; that must be addressed to meet the single-tooltip requirement.

**File map**

- `src/ui/dialog_layout.rs`: shared tooltip, wrapped text, and a label widget that retains egui layout, selection, and accessibility without the automatic truncation tooltip.
- `src/ui/controls.rs`: scan-target and folder-scope labels, search icon geometry, status tooltip.
- `src/ui/dialogs.rs`: header target label and truncated status message.
- `src/ui/results.rs`: flat-list folder label; existing file and tree buttons already use `path_tooltip`.
- `src/ui/tests/path_tooltip.rs`, `src/ui/tests/controls_layout.rs`, `src/ui/tests/header.rs`, `src/ui/tests/dialog_layout.rs`: focused egui regression tests.

---

### Task 1: Single path tooltip, including truncated labels

**Files:**
- Modify: `src/ui/dialog_layout.rs`
- Modify: `src/ui/controls.rs`
- Modify: `src/ui/dialogs.rs`
- Modify: `src/ui/results.rs`
- Test: `src/ui/tests/path_tooltip.rs`
- Test: `src/ui/tests/controls_layout.rs`
- Test: `src/ui/tests/header.rs`
- Test: `src/ui/tests/dialog_layout.rs`

**Interfaces:**
- Consumes: `path_tooltip(response: egui::Response, text: &str) -> egui::Response`.
- Produces: `path_display_label(label: egui::Label) -> impl egui::Widget`, used only for labels that have an explicit path/message tooltip.
- Retains the existing `path_label(ui: &mut egui::Ui, path: &str) -> egui::Response` interface.

- [ ] **Step 1: Add a regression for the duplicate automatic tooltip.**

Add this test to `src/ui/tests/path_tooltip.rs`. `hovered`, `long_state`, and `tooltip` are already provided by that module:

```rust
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
        .filter(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Text(shape)
                if shape.galley.job.text == folder && !shape.galley.elided
        ))
        .count();
    assert_eq!(tooltip_shapes, 1, "there must be exactly one full-path tooltip");
    assert_tooltip_bounds(&output, &folder, width);
}
```

The inline truncated galley has `elided == true`; the two competing tooltip galleys are not elided. This distinguishes them without counting the inline path.

- [ ] **Step 2: Run the regression.**

Run: `cargo test truncated_folder_cell_has_only_one_full_path_tooltip`

Expected before the fix: FAIL, with two full-path tooltip text shapes.

- [ ] **Step 3: Preserve egui label behavior but suppress its automatic elision tooltip.**

Add this function to `src/ui/dialog_layout.rs`. It uses egui's public label layout and selection APIs and consumes the same automatic widget ID as the original label. It intentionally does not call `on_hover_text` when the galley is elided; the caller attaches the single full-path tooltip.

```rust
pub(super) fn path_display_label(label: egui::Label) -> impl egui::Widget {
    move |ui: &mut egui::Ui| {
        let (pos, galley, response) = label.layout_in_ui(ui);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), galley.text())
        });
        if ui.is_rect_visible(response.rect) {
            let color = ui.visuals().text_color();
            let underline = if response.has_focus() || response.highlighted() {
                egui::Stroke::new(1.0, color)
            } else {
                egui::Stroke::NONE
            };
            if ui.style().interaction.selectable_labels {
                egui::text_selection::LabelSelectionState::label_text_selection(
                    ui, &response, pos, galley, color, underline,
                );
            } else {
                ui.painter().add(
                    egui::epaint::TextShape::new(pos, galley, color)
                        .with_underline(underline),
                );
            }
        }
        response
    }
}
```

Use this wrapper only with labels whose selection and sense are not explicitly overridden. In `src/ui/results.rs`, import it alongside `path_tooltip` and change the flat-list folder cell to:

```rust
let response = cell_ui.add(path_display_label(
    egui::Label::new(egui::RichText::new(folder.clone()).monospace()).truncate(),
));
path_tooltip(response, &folder);
```

In `src/ui/controls.rs`, import `path_display_label` and `path_tooltip` from `super::dialog_layout`. For the scan-target chip, replace the `ui.add_sized(...).on_hover_text(...)` expression with:

```rust
let response = ui.add_sized(
    [153.0, ui.spacing().interact_size.y],
    path_display_label(
        egui::Label::new(
            egui::RichText::new(target_text.as_str())
                .font(egui::FontId::monospace(11.0)),
        )
        .truncate(),
    ),
);
path_tooltip(response, &target_text);
```

For the folder-scope label, replace the `ui.add_sized(...).on_hover_text(...)` expression with:

```rust
let response = ui.add_sized(
    [150.0, ui.spacing().interact_size.y],
    path_display_label(egui::Label::new(folder_label.clone()).truncate()),
);
path_tooltip(response, &folder_label);
```

In `src/ui/dialogs.rs`, import `path_display_label`. Inside the header chip, wrap the existing `egui::Label::new(...).truncate()` in `path_display_label(...)`; keep the frame response passed to `path_tooltip`. The inner label must not independently generate a second tooltip when its already-shortened text is elided.

The status message can include a repair path. In `draw_status_bar`, replace the existing label and tooltip expression with:

```rust
let response = ui.add(path_display_label(egui::Label::new(text).truncate()));
path_tooltip(response, state.status_message.as_str());
```

Keep the buttons, their response handling, and all path-bearing state unchanged. `Button::truncate()` does not create egui's automatic label tooltip, so the existing results buttons remain unchanged.

- [ ] **Step 4: Make the normal and tall tooltip branches mutually exclusive.**

In `src/ui/dialog_layout.rs`, extract the body of `wrapped_job` into a style-based helper so it can be used without creating a tooltip UI:

```rust
fn wrapped_job_with_style(
    style: &egui::Style,
    text: &str,
    width: f32,
) -> egui::text::LayoutJob {
    let font_id = style
        .text_styles
        .get(&egui::TextStyle::Body)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(14.0));
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat::simple(font_id, style.visuals.text_color()),
    );
    job.wrap.max_width = width.max(1.0);
    job.wrap.break_anywhere = true;
    job
}

fn wrapped_job(ui: &egui::Ui, text: &str, width: f32) -> egui::text::LayoutJob {
    wrapped_job_with_style(ui.style(), text, width)
}
```

In `path_tooltip`, immediately after `let id = ...`, add the following early return. Leave the existing popup positioning, scroll area, and rect persistence code below it unchanged:

```rust
let width = (dialog_max_width(screen.width()) - 16.0).max(1.0);
let job = wrapped_job_with_style(&ctx.style(), text, width);
let height = ctx.fonts(|fonts| fonts.layout_job(job).size().y);
if height <= (screen.height() - 48.0).max(0.0) {
    ctx.data_mut(|data| data.remove::<egui::Rect>(id));
    response.clone().on_hover_ui(|ui| {
        ui.set_max_width(width);
        let job = wrapped_job(ui, text, ui.available_width());
        ui.add(egui::Label::new(job).wrap());
    });
    return response;
}
```

Replace the existing `if !open && !pointer_action_on_response { response.clone().on_hover_ui(...); }` block with:

```rust
if !open && !pointer_action_on_response && response.hovered() {
    let delay = ctx.style().interaction.tooltip_delay;
    let (still_for, since_click) = ctx.input(|input| {
        (
            input.pointer.time_since_last_movement(),
            input.pointer.time_since_last_click(),
        )
    });
    if still_for >= delay && since_click >= delay {
        open = true;
    } else {
        ctx.request_repaint_after_secs((delay - still_for.min(since_click)).max(0.0));
    }
}
```

This keeps hover activation delayed and click suppression explicit, while avoiding the empty egui tooltip formerly created in the transition frame. Retain the existing `previous` popup rect check so moving into the popup and scrolling continues to work.

- [ ] **Step 5: Cover hover transitions and preserve actions.**

Add these assertions to the existing `path_tooltip_tall_content_scrolls_with_pointer_over_popup` test immediately after the first `hovered(...)` call:

```rust
let full_shapes = output.shapes.iter().filter(|clipped| matches!(
    &clipped.shape,
    egui::Shape::Text(shape)
        if shape.galley.job.text == full && !shape.galley.elided
)).count();
assert_eq!(full_shapes, 1, "tall hover must show one complete path");
```

After its existing scroll assertions, move the pointer well away from the target and popup and verify the popup closes:

```rust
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
```

In `src/ui/tests/controls_layout.rs`, add:

```rust
#[test]
fn target_and_folder_scope_each_show_one_path_tooltip() {
    let path = PathBuf::from(format!("C:\\Library\\{}", "long-folder".repeat(12)));
    let full = path.display().to_string();
    for target_index in 0..2 {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        context.style_mut(|style| {
            style.interaction.tooltip_delay = 0.0;
            style.interaction.show_tooltips_only_when_still = false;
        });
        let mut state = initialized_state(Mode::Media);
        state.scan_target = ScanTarget::Custom(path.clone());
        state.parent_filter = Some(path.clone());
        let (output, _) = render(&context, &state, 1280.0, vec![]);
        let mut positions: Vec<_> = output.shapes.iter().filter_map(|clipped| {
            match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == full => Some(shape.pos),
                _ => None,
            }
        }).collect();
        positions.sort_by(|a, b| a.y.total_cmp(&b.y));
        assert_eq!(positions.len(), 2, "both inline paths must be present");
        let pos = positions[target_index] + egui::vec2(2.0, 2.0);
        let _ = render(&context, &state, 1280.0, vec![egui::Event::PointerMoved(pos)]);
        let (output, actions) = render(&context, &state, 1280.0, vec![]);
        assert!(actions.is_empty());
        let tooltip_count = output.shapes.iter().filter(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Text(shape)
                if shape.galley.job.text == full && !shape.galley.elided
        )).count();
        assert_eq!(tooltip_count, 1, "chip {target_index} must show one tooltip");
    }
}
```

In `src/ui/tests/header.rs`, add:

```rust
#[test]
fn shortened_header_target_shows_only_one_full_tooltip() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    context.style_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    let mut state = initialized_state(Mode::Media);
    let path = PathBuf::from(format!("C:\\{}\\終端.jpg", "長".repeat(80)));
    let full = path.display().to_string();
    state.scan_target = ScanTarget::Custom(path);
    let (output, _) = render(&context, &state, true, 1280.0, vec![]);
    let pos = output.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) if shape.galley.job.text.contains('…') => {
            Some(shape.pos + egui::vec2(2.0, 2.0))
        }
        _ => None,
    }).expect("shortened target is visible");
    let _ = render(&context, &state, true, 1280.0, vec![egui::Event::PointerMoved(pos)]);
    let (output, actions) = render(&context, &state, true, 1280.0, vec![]);
    assert!(actions.is_empty());
    let count = output.shapes.iter().filter(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Text(shape) if shape.galley.job.text == full && !shape.galley.elided
    )).count();
    assert_eq!(count, 1);
}
```

In `src/ui/tests/dialog_layout.rs`, replace the existing `assert!(tooltip.shapes.iter().any(...))` in `path_tooltip_keeps_complete_unicode_text_and_count_rows_are_stable` with:

```rust
let full_target = format!("Target: {path}");
let count = tooltip.shapes.iter().filter(|clipped| matches!(
    &clipped.shape,
    egui::Shape::Text(shape) if shape.galley.job.text == full_target && !shape.galley.elided
)).count();
assert_eq!(count, 1);
```

In the same test module, add this first-transition regression, which detects an empty egui tooltip frame even when it contains no text:

```rust
#[test]
fn tall_path_first_popup_frame_has_no_empty_egui_tooltip() {
    fn render_frame(
        context: &egui::Context,
        text: &str,
        time: f64,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, egui::Rect, egui::Id) {
        let mut rect = egui::Rect::NOTHING;
        let mut id = egui::Id::NULL;
        let output = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO, egui::vec2(440.0, 600.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.label("Hover target");
                    rect = response.rect;
                    id = response.id;
                    super::super::dialog_layout::path_tooltip(response, text);
                });
            },
        );
        (output, rect, id)
    }

    let context = egui::Context::default();
    crate::theme::apply(&context);
    let text = format!("C:\\{}", "long-directory\\".repeat(500));
    let (_, target_rect, target_id) = render_frame(&context, &text, 1.0, vec![]);
    let pos = target_rect.center();
    let _ = render_frame(&context, &text, 2.0, vec![egui::Event::PointerMoved(pos)]);
    let (popup_frame, _, _) = render_frame(&context, &text, 3.0, vec![]);
    assert_eq!(popup_frame.shapes.iter().filter(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Text(shape) if shape.galley.job.text == text
    )).count(), 1);
    let _ = render_frame(&context, &text, 3.1, vec![]);
    assert!(!egui::containers::popup::was_tooltip_open_last_frame(&context, target_id));
}
```

- [ ] **Step 6: Run focused tests.**

Run:

```powershell
cargo test path_tooltip
cargo test controls_layout
cargo test header
cargo test dialog_layout
```

Expected: all selected tests pass, including the existing tree selection, file click, double-click, context-menu, Unicode, scrolling, and responsive-layout tests.

- [ ] **Step 7: Commit the task.**

```powershell
git add -- src/ui/dialog_layout.rs src/ui/controls.rs src/ui/dialogs.rs src/ui/results.rs src/ui/tests/path_tooltip.rs src/ui/tests/controls_layout.rs src/ui/tests/header.rs src/ui/tests/dialog_layout.rs
git commit -m "fix: show one tooltip for paths" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 2: Align search magnifier without changing the text edit ID

**Files:**
- Modify: `src/ui/controls.rs`
- Test: `src/ui/tests/controls_layout.rs`

**Interfaces:**
- Consumes: `draw_search_group(ui: &mut egui::Ui, state: &ApplicationState, actions: &mut Vec<ApplicationAction>, width: f32)`.
- Produces: the same search widget and `ApplicationAction::SetSearch(String)` behavior, with corrected icon geometry.

- [ ] **Step 1: Add a geometry regression.**

Add to `src/ui/tests/controls_layout.rs`:

```rust
#[test]
fn search_magnifier_is_inside_left_padding_and_vertically_centered() {
    for width in [1280.0_f32, 900.0, 760.0, 440.0] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let state = initialized_state(Mode::Media);
        let (output, actions) = render(&context, &state, width, vec![]);
        assert!(actions.is_empty());
        let frame = input_frame_rects(&output)[0];
        let icon = output.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(circle)
                if circle.stroke.color == controls_style::SLATE_500
                    && (circle.radius - 14.0 * 0.32).abs() < 0.1
                    && frame.contains(circle.center) =>
            {
                Some(circle)
            }
            _ => None,
        }).expect("search magnifier circle is inside the search frame");
        let slot_center_x = frame.left()
            + f32::from(controls_style::SEARCH_PADDING_X)
            + 13.0;
        assert!(
            (icon.center.x - (slot_center_x - 14.0 * 0.08)).abs() <= 2.0,
            "icon must be centered in the reserved left margin: {:?}, {frame:?}",
            icon.center
        );
        assert!(
            (icon.center.y - (frame.center().y - 14.0 * 0.08)).abs() <= 2.0,
            "icon must be vertically centered: {:?}, {frame:?}",
            icon.center
        );
        let hint = text_position(&output, SEARCH_PLACEHOLDER).expect("hint is visible");
        assert!(icon.center.x + icon.radius < hint.x, "icon must not overlap hint");
    }
}
```

- [ ] **Step 2: Run the regression.**

Run: `cargo test search_magnifier_is_inside_left_padding_and_vertically_centered`

Expected before the fix: FAIL because egui 0.31.1 returns the text edit's inner response rect, after subtracting the 26-point left margin; the old `response.rect.left() + 13.0` paints the icon inside the text area.

- [ ] **Step 3: Paint within the existing margin.**

In `draw_search_group`, replace only the current `icon_rect` construction with:

```rust
let icon_slot = egui::Rect::from_min_max(
    egui::pos2(response.rect.left() - 26.0, response.rect.top()),
    egui::pos2(response.rect.left(), response.rect.bottom()),
);
let icon_rect = egui::Rect::from_center_size(
    icon_slot.center(),
    egui::vec2(14.0, 14.0),
);
```

Keep `.margin(egui::Margin { left: 26, right: 4, top: 2, bottom: 2 })`, the existing `ui.add_sized`, hint, `response.changed()` check, and action dispatch. No extra widget, child UI, or explicit ID is introduced.

- [ ] **Step 4: Verify layout and behavior.**

Run:

```powershell
cargo test search_magnifier_is_inside_left_padding_and_vertically_centered
cargo test controls_layout
cargo test search_filters_and_pagination_build_a_bounded_database_query
```

Expected: all pass. Manually launch `cargo run`, focus the search field, type and edit a query, and confirm filtering still updates while the icon remains left of text at wide and narrow window widths.

- [ ] **Step 5: Commit the task.**

```powershell
git add -- src/ui/controls.rs src/ui/tests/controls_layout.rs
git commit -m "fix: align search magnifier" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 3: Full verification

**Files:**
- Test: existing repository tests; no new files.

**Interfaces:**
- Consumes: Tasks 1 and 2, with no pending source edits.
- Produces: verified test, formatting, and lint results.

- [ ] **Step 1: Run repository checks.**

```powershell
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Expected: all commands exit with code 0. If formatting fails, run `cargo fmt`, inspect the diff, and rerun all three commands. Fix failures caused by these changes; report unrelated baseline failures with their exact output.

- [ ] **Step 2: Verify the native UI.**

Run `cargo run`. At wide and narrow window widths hover a long scan target, folder scope, results folder, filename, and dialog path. Verify one tooltip per hovered item, full path on hover, compact inline labels, and usable adjacent controls. Use a sufficiently long path to scroll a tall tooltip; move away and confirm dismissal. Confirm search typing, result selection, double-click, context menu, and scan controls still work. Do not start a scan without consent.

- [ ] **Step 3: Inspect the final diff.**

```powershell
git status --short
git --no-pager log -2 --oneline
```

Expected: task commits are present, no unintended source changes or temporary files were introduced, and pre-existing unrelated files remain untouched.
