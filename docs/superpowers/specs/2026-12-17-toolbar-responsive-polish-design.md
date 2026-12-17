# Toolbar Responsive Polish Design

## Goal

Fix two narrow-width layout issues in the toolbar in `src/ui.rs` without
changing behavior.

## Changes

1. **Month filter stays together.** In `draw_filter_controls`, the `Month`
   label, `YYYY` input, `-` separator, and `MM` input are grouped in one nested
   horizontal sub-row. When the filter row wraps, the whole `Month YYYY - MM`
   group moves to the next line as one unit, so `MM` never wraps alone.

2. **Scan button has room.** In `draw_scan_group`, the `Scan ▾` menu button gets
   a minimum width of about 72px so its label and arrow are not cramped on
   narrow widths.

## Out of scope

- `src/scan_menu.rs`, `src/theme.rs`, scan, elevation, indexing, and filtering
  logic.
- File-row context menu behavior.
- Month filter parsing, validation, and `SetMonthFilter` action semantics.

## Verification

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`
