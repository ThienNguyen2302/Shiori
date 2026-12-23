# Filter Bar Responsive Layout Implementation Plan

> **For agentic workers:** REQUIRED SUB-SILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lay out the five filter and scan groups in predictable, balanced rows without right-edge clipping.

**Architecture:** Give Part 2 its own row selection and group rendering; leave the shared `draw_split_row` used by Part 3 untouched. Measure the rendered groups before choosing rows, then render each group once interactively; the sizing pass must not emit actions or alter visible widget IDs. Keep the existing vertical scroll area and render the bar independently in layout tests so even vertically clipped rows can be inspected.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, existing headless egui tests.

## Global Constraints

- Preserve business logic, filter matching, `ApplicationAction` variants, `"Type"` and `"Drive"` ComboBox ID salts, `scan_menu_action`, and `scan_controls_disabled()`.
- Preserve the `scan_controls` ScrollArea ID and height bounds, input frames, painted icons, and plain Scan button.
- Do not change the header, `results.rs`, Folder Tree, Flat List, dialogs, or `theme.rs`.
- Keep 6 px within a group, 8 px between groups and rows, and 8 px above the folder-scope strip.
- Search input width remains within `SEARCH_MIN_WIDTH..=SEARCH_MAX_WIDTH` (200–235 px).
- Keep Clear all filters and Scan together, including at 440 px.
- Every implementation commit must include `Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>`.

## File Structure

| File | Responsibility |
| --- | --- |
| `src/ui/controls.rs` | Extract and arrange the existing five groups; keep the shared `draw_split_row` intact. |
| `src/ui/mod.rs` | Remove filter-only constants that become unused; retain `SPLIT_ROW_MIN_WIDTH` for results. |
| `src/ui/tests/controls_layout.rs` | Exercise actual rendered rows, group bounds, spacing, first-frame behavior, and actions. |

No dependency, theme, prototype, or results-view changes are needed.

---

### Task 1: Test and implement the responsive filter bar

**Files:**
- Modify: `src/ui/controls.rs`
- Modify: `src/ui/mod.rs`
- Test: `src/ui/tests/controls_layout.rs`

**Interfaces:**
- Consumes: `draw_scan_filter_bar(&mut egui::Ui, &ApplicationState, &mut Vec<ApplicationAction>)`, the existing group controls, `controls_style::{FIELD_GAP, GROUP_GAP, SECTION_GAP}`, and `SEARCH_MIN_WIDTH`/`SEARCH_MAX_WIDTH`.
- Produces: the same bar and action behavior, with explicit responsive rows. Expose `draw_scan_filter_bar` as `pub(super)` so the sibling test module can render it without the scroll area's height limit.
- Preserve `draw_split_row` and its signature: `fn(&mut egui::Ui, &mut Vec<ApplicationAction>, f32, impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>), impl FnOnce(&mut egui::Ui, &mut Vec<ApplicationAction>))`.

- [ ] **Step 1: Add a failing rendered-row test**

Add the following to `src/ui/tests/controls_layout.rs`. The helper renders the real bar inside the same card and central-panel padding as production, but does not put it inside the vertically bounded scroll area. This makes all five rows observable at 440 px. A fresh context per case checks the first frame.

```rust
fn render_bar(width: f32) -> egui::FullOutput {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);
    let mut actions = Vec::new();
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
                crate::theme::card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::super::controls::draw_scan_filter_bar(ui, &state, &mut actions);
                });
            });
        },
    )
}

#[test]
fn filter_bar_uses_balanced_rows_on_the_first_frame() {
    let cases: &[(f32, &[&[&str]])] = &[
        (1280.0, &[&["Name, extension, or path", "Type", "Drive", "Month", "Clear all filters", "Scan"]]),
        (900.0, &[&["Name, extension, or path", "Type", "Drive", "Month"], &["Clear all filters", "Scan"]]),
        (760.0, &[&["Name, extension, or path"], &["Type", "Drive"], &["Month", "Clear all filters", "Scan"]]),
        (440.0, &[&["Name, extension, or path"], &["Type"], &["Drive"], &["Month"], &["Clear all filters", "Scan"]]),
    ];
    for (width, rows) in cases {
        let output = render_bar(*width);
        let mut previous_y = None;
        for row in *rows {
            let first = text_position(&output, row[0])
                .unwrap_or_else(|| panic!("{} missing at width {width}", row[0]));
            for label in *row {
                let position = text_position(&output, label)
                    .unwrap_or_else(|| panic!("{label} missing at width {width}"));
                assert!(
                    (position.y - first.y).abs() <= 4.0,
                    "{label} is not on row {} at width {width}: {position:?} vs {first:?}",
                    row[0]
                );
            }
            if let Some(y) = previous_y {
                assert!(first.y > y + 8.0, "rows overlap at width {width}");
            }
            previous_y = Some(first.y);
        }
    }
}
```

Temporarily make `draw_scan_filter_bar` `pub(super)` so the test compiles; this does not change application behavior.

- [ ] **Step 2: Run the test and confirm a layout failure**

Run `cargo test filter_bar_uses_balanced_rows_on_the_first_frame`.
Expected: the test compiles and fails because the current independently wrapped filters and Scan group do not produce the requested row distribution. If linking fails because MSVC Build Tools are unavailable, record that blocker and run this step on a Rust/MSVC machine; do not treat a linker error as the expected test failure.

- [ ] **Step 3: Extract the five existing groups without changing their actions**

In `src/ui/controls.rs`, extract the existing Search, Type, Drive, and Month bodies into separate private drawing functions, and move the existing Clear button next to `draw_scan_group` in a single `ui.horizontal` group. Keep each action-producing block intact. Give every group a `ui.horizontal` scope with `ui.spacing_mut().item_spacing.x = controls_style::FIELD_GAP`; in particular use that spacing between Clear and Scan and between the search icon and input.

The group interface must pass the same state and action vector as today:

```rust
fn draw_search_group(ui: &mut egui::Ui, state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>, width: f32);
fn draw_type_group(ui: &mut egui::Ui, state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>);
fn draw_drive_group(ui: &mut egui::Ui, state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>);
fn draw_month_group(ui: &mut egui::Ui, state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>);
fn draw_action_group(ui: &mut egui::Ui, state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>);
```

These are signatures, not standalone declarations: implement each by moving its existing control code. Search must retain its frame and icon, Type and Drive their original ComboBox salts and callbacks, Month both framed edits and the single `SetMonthFilter` action, and the action group the existing Clear action followed by the unchanged Scan menu.

- [ ] **Step 4: Measure the actual groups and select rows**

Before rendering interactive groups, obtain each group's natural width in a separate `UiBuilder::sizing_pass().invisible()` child with a **distinct ID salt** and a throwaway action vector. Use a sufficiently wide child rectangle and `SEARCH_MIN_WIDTH` for the search measurement. Never reuse the interactive child's IDs or dispatch the throwaway vector. Measure again each frame so selected drive/category text and font changes are included. Ensure invisible measurement cannot open a menu or mutate interactive focus. Do not rely on the previous-frame Scan width or a magic width that can underestimate the first frame.

Use the following deterministic row policy, where `widths` are the five measured group widths in Search, Type, Drive, Month, Actions order and `available` is the actual content width after padding and any scroll-bar reservation:

```rust
fn filter_rows(available: f32, widths: [f32; 5]) -> Vec<Vec<usize>> {
    let gap = controls_style::GROUP_GAP;
    let fits = |indices: &[usize]| {
        indices.iter().map(|&i| widths[i]).sum::<f32>()
            + gap * indices.len().saturating_sub(1) as f32
            <= available
    };
    if available >= 1000.0 && fits(&[0, 1, 2, 3, 4]) {
        vec![vec![0, 1, 2, 3, 4]]
    } else if available >= 800.0 && fits(&[0, 1, 2, 3]) {
        vec![vec![0, 1, 2, 3], vec![4]]
    } else if available >= 800.0 && fits(&[1, 2, 3, 4]) {
        vec![vec![0], vec![1, 2, 3, 4]]
    } else if available >= 500.0
        && widths[1].max(widths[2]) * 2.0 + gap <= available
        && widths[3].max(widths[4]) * 2.0 + gap <= available
    {
        vec![vec![0], vec![1, 2], vec![3, 4]]
    } else {
        vec![vec![0], vec![1], vec![2], vec![3], vec![4]]
    }
}
```

The thresholds are content widths, not viewport widths. Check the real measurements against the four required viewport cases; adjust the thresholds if necessary while retaining the specified row policy. The 900 px fallback is only considered if its preferred row does not fit. At widths below the widest indivisible group, use an inner horizontal scroll area for that group rather than clipping it; keep the outer `scan_controls` scroll area unchanged.

- [ ] **Step 5: Render the selected rows**

Render the selected groups in order in explicit horizontal rows under a vertical container whose `item_spacing` is `(8, 8)`. For `[1, 2]` and `[3, 4]` in the paired arrangement, allocate two cells of `(available - 8) / 2` width; align each group at the start of its cell and never shrink a group below its measured width. For other rows, allocate each group its measured width, with 8 px between adjacent groups. Search can grow into remaining row space but must be clamped to 200–235 px; on a Search-only row use 235 px. Render each group only once in the interactive pass. Keep the existing 8 px section gap and error placement.

Remove `scan_group_width_id`, `scan_group_width`, and the Scan-only previous-frame measurement if they are no longer used. Remove `SCAN_GROUP_DEFAULT_WIDTH` and `FILTER_CONTROLS_RESERVED_WIDTH` from `src/ui/mod.rs` only after confirming they have no remaining callers. Replace the old test `scan_group_width_is_measured_for_the_next_frame` with first-frame bounds coverage; it tests an implementation detail that no longer exists.

- [ ] **Step 6: Add bounds, spacing, and regression checks**

In `src/ui/tests/controls_layout.rs`, extend the first-frame test with helpers that identify the search and month input-frame rectangles, Type/Drive ComboBox rectangles, and Clear/Scan button rectangles from rendered shapes. Check the **actual rectangle right edge against the containing content clip rectangle**, not merely the text's right edge or the screen width. Assert all five group bounds at 1280, 900, 760, and 440 px, including the Scan button; include a second-frame render to catch measurement/ID instability.

For the 760 px case, assert the two pair-cell widths are equal and that each control stays within its own cell. Assert 6 px inside the action group, at least 8 px between adjacent group bounds, 8 px between row bounds, and 8 px from the last row to the folder-scope strip. Check the search frame width is 200–235 px and its placeholder is inside it. Inspect the bar independently as in Step 1, and also render `draw_main` to check the unchanged scroll area clips vertically as expected; do not mistake intended vertical scrolling for right-edge clipping.

Add an intermediate-width case on either side of each layout breakpoint and verify no group is split or crosses the right content edge. With a selected drive and each mode, repeat the bounds checks to ensure different selected labels do not overflow. Add interaction tests using egui pointer events: clicking Clear emits exactly `ApplicationAction::ClearFilters`; clicking Scan opens the existing menu; an active job still disables Scan. Retain the existing filter action and menu tests and verify no actions are generated by the sizing pass.

- [ ] **Step 7: Verify**

Run the following on a machine with Rust and MSVC Build Tools:

```powershell
cargo test ui::tests::controls_layout
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: all commands exit 0. If `cargo fmt --check` reports formatting differences, run `cargo fmt` and repeat the check. Review `git diff --check` and inspect the diff to confirm `results.rs`, `theme.rs`, and unrelated UI are unchanged.

- [ ] **Step 8: Commit the implementation**

```powershell
git add src/ui/controls.rs src/ui/mod.rs src/ui/tests/controls_layout.rs
git commit -m "fix: balance responsive filter bar rows" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```
