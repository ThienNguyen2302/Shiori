# Path Tooltip and Search Icon Fixes Design

## Goal

1. Every path display shows exactly one tooltip on hover, with no stacked tooltips.
2. The search magnifier is correctly placed and aligned inside the search field.

Underlying actions, widget IDs, and state logic must not change.

## Scope

In scope:

- `path_tooltip` in `src/ui/dialog_layout.rs`
- Path tooltip call sites in `src/ui/controls.rs` (scan-target chip, folder-scope label) and `src/ui/results.rs` (path cells)
- Search group icon placement in `src/ui/controls.rs` (`draw_search_group`)
- Tests in `tests/path_tooltip.rs` and `tests/controls_layout.rs`

Out of scope:

- Inline path labels (`path_label` / `path_preview`). They keep their compact two-row middle-ellipsis layout.
- The header "Active scan target" chip in `src/ui/dialogs.rs`. It already uses `path_tooltip` and keeps its behavior.

## Design

### 1. Single path tooltip

`path_tooltip` chooses one presentation mode before drawing:

- Measure the wrapped text height outside any hover closure.
- If the text fits within the screen height, show one `on_hover_ui` tooltip.
- If it is taller than the screen, show only the scrollable popup. The popup stays open while the pointer is over it, and the existing click and pointer-tracking behavior is kept.

The current code can open both at once in the frame where it discovers the text is tall. Deciding the mode up front removes that race.

Every path display uses this helper, including the scan-target chip, the folder-scope label, and the results-row path cells. Both scan-target chips remain. Each shows one tooltip.

### 2. Search icon placement

`draw_search_group` reserves a fixed-size icon slot inside the input frame using layout. The magnifier is centered in that slot, and the text edit's left margin is reduced to match. This replaces the hard-coded `left() + 13.0` offset. The `TextEdit` widget, its ID, the `SetSearch` dispatch, and state handling are unchanged.

## Verification

- Update `tests/path_tooltip.rs` so one hover produces one tooltip, and tall paths still produce only the scrollable popup.
- Update `tests/controls_layout.rs` so the magnifier lies inside the input frame and is vertically centered on it.
- Run `cargo test`, `cargo fmt --check`, and `cargo clippy --all-targets -- -D warnings`.
