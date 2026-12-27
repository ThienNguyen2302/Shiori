# Scan Dialog Visual Polish Design

## Goal and scope

Improve the visual rhythm of the Confirm scan dialog and Scanning progress
popup at 1280, 900, 760, and 440 logical px. This is a focused refinement of
the existing dialog design, not a change to scan behavior or the modal system.

## Layout

- **Confirm scan:** Provide comfortable separation between the existing window
  header, prompt, and action group. Give the three full-width buttons
  consistent spacing and comfortable padding, preserving their order: Full Scan
  (Administrator), Standard Scan, then Cancel.
- **Scanning:** Add consistent vertical spacing between the heading, target,
  progress indicator, visited count, current directory, and cancellation
  controls. Keep the existing animated progress bar and its embedded indicator;
  leave breathing room at the right edge rather than introducing a separate
  spinner. Keep Cancel left-aligned with the content and provide comfortable
  space around it.
- Retain the existing dialog width bounds, window placement, and readable,
  unclipped content at each supported width. Layout must remain stable as scan
  counts and paths change.

## Boundaries and behavior

The changes are local to dialog presentation in `src/ui/dialogs.rs`, with
`src/ui/dialog_layout.rs` kept within its source-file-length limit. Keep
`path_label`, `stable_count_label`, `src/ui/theme.rs`, existing widget and
window IDs, actions, state transitions, and the X and Cancel enable/disable
rules intact. Keep confirmation dismissal and scan cancellation behavior
unchanged. No dependencies are required.

## Verification

Update the headless tests in `src/ui/tests/dialog_layout.rs` to check the
dialog content, button ordering and spacing, progress-indicator placement,
Cancel alignment, and viewport and clipping bounds at all four widths. Retain
the existing action, dismissal, disabled-control, count, and path-stability
assertions. Check that progress and long-path updates do not shift the popup
or its controls.

Run `cargo fmt --check`, the focused dialog layout tests,
`cargo clippy --all-targets -- -D warnings`, and `cargo test`. If the MSVC
linker is unavailable, report explicitly which checks could not run and do
not claim those checks passed.
