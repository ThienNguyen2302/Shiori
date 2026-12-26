# Dialogs, Empty/Scanning States, and Long-Path Tooltips Design

## Goal

Refine the layout of dialogs, the empty and scanning states, and long-path
tooltips so they stay readable and inside the viewport at 1280, 900, 760, and
440 logical px. This is Phase 4 of `plans.txt`. Business logic, reducer state
transitions, widget and scroll-area IDs, selection, context menus, two-axis
scrolling, and filter/mode behavior do not change.

## Scope

- **Dialogs** in `src/ui/dialogs.rs`: Confirm scan, Scanning progress popup,
  File no longer available notice, and admin status hover message.
- **Empty and scanning states** in `src/ui/results.rs` (`draw_results`) and the
  status bar in `src/ui/dialogs.rs`.
- **Long-path tooltips** on file and folder paths in `src/ui/results.rs`,
  including the ` > ` breadcrumb.
- **Out of scope**: theme tokens, the results table layout, Folder Tree
  pagination, and any restyling of the modal system.

## Architecture

A new module, `src/ui/dialog_layout.rs`, owns the shared layout rules. Dialogs,
the empty state, and tooltips all call it, so the width and wrap rules are
defined once.

Functions:

- `dialog_max_width(viewport_width: f32) -> f32`: caps dialog and tooltip width
  to the viewport minus margins, so content fits at 440 px.
- `path_label(ui, path: &str)`: wraps the path across lines. Only the on-screen
  text is middle-truncated when it still does not fit. The full path is shown in
  the tooltip. The actionable path is never changed.
- `stable_count_label(ui, count: u64)`: reserves a fixed width for the visited
  count so the scanning popup does not jump as numbers grow.
- `centered_empty_state(ui, title: &str, hint: &str)`: centers and wraps the
  empty-state block.

`results.rs` and `dialogs.rs` consume these helpers. They do not own width
logic themselves.

## Component behavior

- **Confirm scan**: text wraps inside the capped width. Full Scan, Standard
  Scan, and Cancel stay full-width and in the same order. Actions are unchanged.
- **Scanning popup**: `Target:` and `Current directory:` use `path_label`. The
  visited count uses `stable_count_label`. The pulsing progress bar keeps a
  fixed width. The X and Cancel buttons keep their enable and disable rules.
- **File no longer available**: the notice text wraps. The Dismiss button
  stays aligned below it.
- **Admin status hover message**: wrapped using the same width cap.
- **Empty state**: uses `centered_empty_state`. While the active mode is
  scanning and has no results yet, the hint reads "Scanning… results appear
  here as they are indexed". Otherwise the existing "No indexed results match
  the current filters." and "This mode has no indexed results yet…" messages
  remain. Switching views or filters must not cause the block to jump.
- **Tooltips**: `on_hover_text` calls for long paths become `on_hover_ui`
  calls on the same `Response`, with wrapping at `dialog_max_width`. Hit
  targets and row layout do not change.

## Error handling

The helpers only lay out text and do not return errors. Path truncation is
display-only. Inputs that cannot be displayed still use the original path for
actions. Empty or zero-width viewports fall back to a minimum width so the
helpers never panic or produce a negative width.

## Testing

- New `src/ui/tests/dialog_layout.rs` contains headless egui tests at 1280,
  900, 760, and 440 logical px. Each test checks:
  - dialog rects stay inside the viewport;
  - buttons do not overlap;
  - path text stays inside its clip;
  - tooltip width does not exceed `dialog_max_width`;
  - the empty and scanning copy is correct for each state.
- Existing layout, hierarchy, alignment, clipping, action, and scroll
  assertions in `src/ui/tests/results_layout.rs` and
  `src/ui/tests/controls_layout.rs` stay in place.
- Verification: `cargo fmt --check`, targeted UI tests,
  `cargo clippy --all-targets -- -D warnings`, and `cargo test`. If the
  MSVC linker is unavailable, report it explicitly.

## Constraints

- No changes to reducer, state, IDs, selection, context menus, or scroll areas.
- The new module must satisfy the source-file-length hook.
- No new dependencies or manifest changes.
