# Prototype Visual Alignment and Scan Control Consolidation Design

## Status and relationship to other documents

Status: approved for planning (2026-12-14).

This revision refines the scan controls in the
[Scan Flow UX Revision](./2026-12-09-scan-flow-ux-design.md). Where the two
documents differ, this document governs the scan toolbar. Its Rescan placement
replaces the scan-flow spec's statement that Rescan stays "immediately
available" next to Scan. All other scan, elevation, consent, index, tree, and
missing-file guarantees in the earlier documents remain in force. The visual
reference is [`shiori_desktop_ui_prototype.html`](../../../shiori_desktop_ui_prototype.html).

## Goals

- Restyle the existing egui UI to the prototype's colors, surfaces, borders,
  rounding, and typography, without changing the layout.
- Leave one primary **Scan ▾** dropdown in the scan toolbar, with no standalone
  Rescan button.
- Put **Rescan current target** first in the dropdown, so the repeat action is
  one click away.
- Keep all elevation and consent behavior unchanged.

## Out of scope

- New controls from the prototype: the Tree/List toggle, the privilege pill
  moved into the top bar, and the active-target chip.
- New fonts or dependencies. The prototype's Inter font is not bundled, so the
  default egui font stays.
- Any change to scanning, indexing, reconciliation, the folder tree, or
  filters.

## Visual theme

A new module, `src/theme.rs`, owns the visual tokens.

- `pub fn apply(ctx: &egui::Context)` sets `egui::Visuals` and spacing from the
  prototype's tokens:
  - Panel background `#eef1f5`. Window and surface `#f8fafc` and `#ffffff`.
  - Border `#e2e8f0`. Text `#0f172a`. Muted text `#64748b`.
  - Accent `#0284c7` (sky-600), hover `#0369a1` (sky-700).
  - Widget hover fill `#f1f5f9`. Selection fill `#e0f2fe`.
  - Rounding about 8 px for controls and 12 px for panels.
- Two helpers, `card_frame()` and `primary_button(text)`, give the toolbar and
  results panel one shared look.
- `apply` runs once when the app is created. Existing `ERROR_COLOR` and status
  colors are adjusted to the same palette.
- Theme code holds only styling constants and helpers. Layouts and behavior are
  unchanged.

## Scan control

The standalone `Rescan` button in `draw_scan_filter_bar` is removed. The
**Scan ▾** primary button uses the accent fill. Its menu items, in order:

1. **Rescan current target**
   - Hidden while the target is All.
   - For a valid custom target: enabled, labeled `Rescan "<name>"`, with the
     full path as the hint. It calls the existing `RequestFullRescan`.
   - For a missing or invalid custom target: enabled. Clicking it reports the
     error and starts no scan. It never falls back to All.
   - Disabled only when no target exists at all, for example All with no
     available drives.
2. **All available drives**: reuses the existing all-drives action.
3. **Choose a folder/drive…**: reuses `RequestCustomPicker`, keeping the
   existing label.

Menu item rules live in a pure function in a new module, `src/scan_menu.rs`.
It takes the scan target, the available drives, and the scan-controls-disabled
state, and returns the ordered items with their title, hint, enabled state,
visibility, and action. The egui code in `ui.rs` only renders those items. This
keeps `ui.rs` from growing further and lets the rules be tested without egui.

The menu uses two-line items, with the title and hint drawn as one button
layout, to match the prototype.

Elevation is unchanged. All three items go through the existing scan path, and
standard or elevated starts still pass through the **Confirm scan** modal with
one-shot `runas`. **Rescan selected folder** stays in the results action bar.

## Testing

- `src/scan_menu.rs` unit tests:
  - `menu_order_puts_rescan_first_then_all_then_choose`.
  - `rescan_is_hidden_while_target_is_all`.
  - `rescan_is_enabled_for_invalid_custom_target_and_reports_error_on_click`:
    the action is `RequestFullRescan`, and the state change does not widen the
    target to All.
  - `rescan_is_disabled_when_all_has_no_drives`.
- Existing UI tests that depended on the standalone Rescan button are updated
  to use the menu action.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.
- Manual: `cargo run` at normal and narrow widths, compared side by side with
  the prototype. Confirm that Scan ▾ shows the three items in order, that the
  hidden and disabled states match the rules above, and that the invalid custom
  target reports an error without scanning.

## Documentation

- Add a revision note to the scan-flow spec, pointing to this document for the
  Rescan placement.
- Update the README's scan description to match the single Scan ▾ dropdown.
