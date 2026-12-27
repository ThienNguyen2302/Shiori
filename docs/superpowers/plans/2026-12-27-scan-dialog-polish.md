# Scan Dialog Visual Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Improve the spacing and hierarchy of the Confirm scan dialog and Scanning popup without changing their behavior.

**Architecture:** Adjust spacing and button padding in the two existing dialog closures. Keep egui's built-in animated progress indicator inside its existing bar, with an inset at the right; extend the existing headless tests to inspect the actual painted geometry.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, Cargo, existing headless egui tests.

## Global Constraints

- Implement `docs/superpowers/specs/2026-12-27-scan-dialog-polish-design.md`.
- Test 1280, 900, 760, and 440 logical px viewports with a 600 px height.
- Preserve dialog width bounds, window placement, widget and window IDs, actions, state transitions, dismissal behavior, and X/Cancel enable/disable rules.
- Do not change `path_label`, `stable_count_label`, `src/ui/theme.rs`, or the existing progress animation.
- Do not add widgets, scopes, IDs, dependencies, or manifest changes. `Ui::add_space` advances the cursor without allocating an auto ID in egui 0.31.1.
- Keep `src/ui/dialog_layout.rs` well below 500 lines and the existing test file below the 800-line hook limit.
- Preserve the untracked `plans.txt`; do not stage or commit implementation changes without user approval.
- If linking is blocked, report the exact error and do not claim tests or Clippy passed. Ask before proceeding without the required red/green test cycle.

## File Map

- Modify `src/ui/dialogs.rs`: local visual spacing, button padding, and progress-bar width only.
- Modify `src/ui/tests/dialog_layout.rs`: focused geometry regressions using its existing rendering and interaction helpers.
- Leave `src/ui/dialog_layout.rs` and `src/ui/theme.rs` unchanged.

---

### Task 1: Refine Confirm scan hierarchy

**Files:**
- Modify: `src/ui/dialogs.rs` (`draw_scan_confirmation`)
- Test: `src/ui/tests/dialog_layout.rs`

**Interfaces:**
- Consume existing test helpers `dialog_context`, `scan_state`, `render_dialogs`, `exact_text_shape`, and `assert_window_is_inside_screen`.
- Produce the test-only helper `painted_button_rect(output: &egui::FullOutput, text: &str) -> egui::Rect` for Task 2.
- Preserve the three existing `ApplicationAction` values and their button order.

- [ ] **Step 1: Add a failing geometry test.** Append this code to `src/ui/tests/dialog_layout.rs`:

```rust
fn painted_button_rect(output: &egui::FullOutput, text: &str) -> egui::Rect {
    let shape = exact_text_shape(output, text);
    let text_rect = egui::Rect::from_min_size(shape.pos, shape.galley.size());
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect)
                if rect.rect.contains_rect(text_rect) && rect.rect.height() < 80.0 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or_else(|| panic!("missing button background: {text}"))
}

#[test]
fn confirmation_has_spacious_full_width_actions() {
    for width in WIDTHS {
        let context = dialog_context();
        let state = scan_state();
        for _ in 0..3 {
            let _ = render_dialogs(&context, &state, width, Vec::new());
        }
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "Confirm scan", width);
        let window = context
            .memory(|memory| memory.area_rect(egui::Id::new("Confirm scan")))
            .expect("Confirm scan window is registered");
        let prompt = exact_text_shape(&output, "Choose how to run this scan:");
        let buttons = [
            painted_button_rect(&output, "Full Scan (Administrator)"),
            painted_button_rect(&output, "Standard Scan"),
            painted_button_rect(&output, "Cancel"),
        ];
        let prompt_bottom = prompt.pos.y + prompt.galley.size().y;
        assert!(buttons[0].top() - prompt_bottom >= 16.0);
        for pair in buttons.windows(2) {
            assert!(pair[1].top() - pair[0].bottom() >= 11.0);
            assert!((pair[0].left() - pair[1].left()).abs() < 0.5);
            assert!((pair[0].right() - pair[1].right()).abs() < 0.5);
        }
        assert!(buttons[0].width() > 200.0);
        assert!(buttons[0].left() - window.left() <= 16.0);
        assert!(window.right() - buttons[0].right() <= 16.0);
    }
}
```

- [ ] **Step 2: Confirm the test fails for the current layout.**

Run `cargo test confirmation_has_spacious_full_width_actions`.
Expected: FAIL on prompt-to-button or inter-button spacing, not compilation. If `link.exe` is missing, record the error and ask the user whether to proceed without runtime verification.

- [ ] **Step 3: Adjust the existing confirmation closure.** Replace only the content inside its `.show(context, |ui| { ... })` closure with:

```rust
let width = dialog_content_width(context);
ui.set_min_width(260.0_f32.min(width));
ui.set_width(width);
ui.add_space(4.0);
ui.label("Choose how to run this scan:");
ui.add_space(12.0);
ui.vertical_centered_justified(|ui| {
    ui.spacing_mut().button_padding.y = 7.0;
    if ui.button("Full Scan (Administrator)").clicked() {
        actions.push(ApplicationAction::ConfirmAdminScan);
    }
    ui.add_space(6.0);
    if ui.button("Standard Scan").clicked() {
        actions.push(ApplicationAction::ConfirmStandardScan);
    }
    ui.add_space(6.0);
    if ui.button("Cancel").clicked() {
        actions.push(ApplicationAction::CancelScanPrompt);
    }
});
ui.add_space(4.0);
```

The existing vertical layout scope remains in place. Do not wrap or replace the buttons with new scopes or change the window's `.open` handling.

- [ ] **Step 4: Verify the task.** Run:

```powershell
cargo test confirmation_has_spacious_full_width_actions
cargo test dialog_buttons_keep_their_actions_at_each_supported_width
cargo test window_close_actions_remain_unchanged
```

Expected: all selected tests pass, including the confirmation actions and close action at every width. Do not commit implementation changes unless the user authorizes it.

---

### Task 2: Refine Scanning progress spacing

**Files:**
- Modify: `src/ui/dialogs.rs` (`draw_scan_progress_popup`)
- Test: `src/ui/tests/dialog_layout.rs`

**Interfaces:**
- Consume `painted_button_rect` and the existing `progress_state`, `render_dialogs`, and `exact_text_shape` test helpers.
- Keep calling the existing `path_label` and `stable_count_label` without modifying them.
- Preserve `scan_popup_close_action`, `RequestCancellation`, and `scan_cancel_controls_enabled`.

- [ ] **Step 1: Add a failing progress geometry test.** Append this code to `src/ui/tests/dialog_layout.rs`:

```rust
#[test]
fn scanning_progress_has_an_inset_bar_and_aligned_cancel() {
    for width in WIDTHS {
        let context = dialog_context();
        let state = progress_state(123, PathBuf::from(r"C:\Photos"));
        for _ in 0..3 {
            let _ = render_dialogs(&context, &state, width, Vec::new());
        }
        let (output, actions) = render_dialogs(&context, &state, width, Vec::new());
        assert!(actions.is_empty());
        assert_window_is_inside_screen(&context, "Scanning", width);
        let window = context
            .memory(|memory| memory.area_rect(egui::Id::new("Scanning")))
            .expect("Scanning window is registered");
        let bar = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape)
                    if shape.fill == context.style().visuals.extreme_bg_color
                        && (shape.rect.height() - 18.0).abs() < 1.0
                        && shape.rect.width() > 96.0 =>
                {
                    Some(shape.rect)
                }
                _ => None,
            })
            .expect("progress bar track is painted");
        let target = exact_text_shape(&output, r"Target: C:\Photos");
        let count = exact_text_shape(&output, "123 entries/directories visited.");
        let current = exact_text_shape(&output, r"Current directory: C:\Photos");
        let cancel = painted_button_rect(&output, "Cancel");
        assert!(window.right() - bar.right() >= 16.0);
        assert!((cancel.left() - target.pos.x).abs() < 2.0);
        assert!(bar.top() > target.pos.y + target.galley.size().y);
        assert!(count.pos.y > bar.bottom());
        assert!(current.pos.y > count.pos.y + count.galley.size().y);
        assert!(cancel.top() > current.pos.y + current.galley.size().y);
        assert!(window.bottom() - cancel.bottom() >= 10.0);
    }
}
```

- [ ] **Step 2: Confirm the test fails for the current layout.**

Run `cargo test scanning_progress_has_an_inset_bar_and_aligned_cancel`.
Expected: FAIL because the existing bar reaches the popup's content edge. If the test cannot link, report the blocker and ask before proceeding without runtime verification.

- [ ] **Step 3: Adjust the existing progress closure.** In `draw_scan_progress_popup`, retain the existing header `ui.horizontal` block exactly. Immediately after that block, replace the remaining statements inside the same `.show(context, |ui| { ... })` closure with:

```rust
ui.add_space(4.0);
path_label(ui, &format!("Target: {target}"));
ui.add_space(4.0);
// The scanner reports no total, so the bar pulses instead of showing a percentage.
let pulse = (ui.input(|input| input.time).sin() * 0.5 + 0.5) as f32;
let progress_width = (ui.available_width() - 12.0).max(0.0);
ui.add(
    egui::ProgressBar::new(pulse)
        .desired_width(progress_width)
        .animate(true),
);
ui.add_space(4.0);
stable_count_label(ui, *count);
ui.add_space(4.0);
path_label(
    ui,
    &format!(
        "Current directory: {}",
        current_directory
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "starting".to_owned())
    ),
);
if *cancel_requested {
    ui.label("Cancelling; waiting for the scan to stop...");
}
ui.add_space(4.0);
if ui
    .add_enabled(cancel_enabled, egui::Button::new("Cancel"))
    .clicked()
{
    open = false;
}
ui.add_space(4.0);
```

Do not add a separate spinner or alter the heading, X button, `open` handling, animation, or cancellation condition.

- [ ] **Step 4: Verify the task and regressions.** Run:

```powershell
cargo test scanning_progress_has_an_inset_bar_and_aligned_cancel
cargo test --lib ui::tests::dialog_layout
cargo test --lib ui::results::results_layout_tests
```

Expected: all selected tests pass, including count/path stability, both cancellation controls in enabled and disabled states, dialog bounds, and results-layout regressions.

- [ ] **Step 5: Run the requested final checks.** Run each separately and record its actual result:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git diff --check
```

Expected: all commands exit successfully. If the MSVC linker is missing, explicitly report which commands failed before project compilation, and do not claim type-checking or test success. If native UI interaction cannot be exercised, report that limitation as well. Check the physical line counts of `src/ui/dialog_layout.rs` and `src/ui/tests/dialog_layout.rs`; the former must remain below 500 and the latter below 800.
