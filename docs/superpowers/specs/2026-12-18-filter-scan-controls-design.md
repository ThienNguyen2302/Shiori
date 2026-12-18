# Filter and Scan Controls Visual Alignment Design

## Goal

Make Part 2 of the main window (the filter bar and scan controls) match the
visual styling and layout of `shiori_desktop_ui_prototype.html`, without
changing application behavior.

## Scope

In scope, all in `src/ui/controls.rs` and related helpers:

- Search input, `Type`, `Drive`, `Month` (YYYY - MM), and `Clear all filters`.
- Scan target readout (chip and tooltip) and the `Scan` menu button and its menu.

Out of scope:

- Part 1 (top header and status strip), which has its own plan.
- Part 3 (results toolbar, `Folder Tree` / `Flat List`), results views, dialogs,
  the bottom status bar, and the global theme.
- `ScrollArea` IDs and height bounds, worker and folder-scope strips.

## Current state versus prototype

| Area | Current (`controls.rs`) | Prototype (`shiori_desktop_ui_prototype.html`, lines 134–300) |
| --- | --- | --- |
| Filter labels | `ComboBox::from_label` (label on the right) | Label left of control, `slate-500` |
| Search | No icon, 200–280 px | Magnifier icon, 165–235 px |
| Scan group | Plain 150 px label + `Scan ▾`, fixed 320 px column | `slate-100` rounded frame, natural width |
| Target readout | Plain text, truncated | Monospace chip, 165 px, hidden below `md` (768 px) |
| Scan button | Text `Scan ▾` | Play icon, `Scan` label, chevron icon |
| Menu | 280 px, two-line items | 288 px (`w-72`), semibold title + grey hint, `sky-50` hover |

## Design

### Layout

- Keep `draw_main`, the `scan_controls` `ScrollArea` ID, its height bounds, and
  the worker and folder-scope sections unchanged.
- Keep `draw_split_row`. Replace the fixed `SCAN_GROUP_WIDTH` (320 px) with the
  scan group's natural width, measured from the previous frame's layout and
  stored in egui memory, so the group uses its natural width.
- Below `SPLIT_ROW_MIN_WIDTH` (760 px), the rows keep their current vertical
  stacking. This is the narrow-width wrapping behavior.

### Filter controls

- Labels (`Type`, `Drive`, `Month`) sit left of their controls, in `slate-500`.
- `ComboBox` widgets use `from_id_salt` with the current label text, so widget
  IDs stay the same.
- Search is 165–235 px wide, with a painted magnifier. Its placeholder is
  unchanged.
- Month inputs are 56 px (YYYY) and 44 px (MM), with a `-` separator.
- `Clear all filters` is a white, bordered button with a `slate-100` hover.

### Scan group

- A `slate-100` rounded frame with a `slate-200` border holds the target chip
  and the Scan button.
- The chip is monospace 11 px in a white bordered box, capped at 165 px. It is
  hidden below 768 px. Its tooltip always shows the full target path. The stored
  path is not changed.
- The Scan button keeps `theme::primary_scope` (`sky-600` / `sky-700`) and adds
  a painted play triangle, the `Scan` label, and a painted chevron.
- The menu is 288 px wide. Each item has a semibold title and a grey hint line,
  with `sky-50` hover. Enabled states and `scan_menu_action` mapping are
  unchanged.

### Icons

- New `src/ui/icons.rs` holds three painted icons: magnifier, play, and chevron.
  Each is drawn with the egui painter at fixed size, so no SVG or font is needed.
- The Part 1 header icon is not moved in this change.

### Files

- `src/ui/controls.rs`: layout and styling changes (about 340 lines now).
- `src/ui/icons.rs`: new, icon painters only.
- `src/ui/mod.rs`: `SCAN_GROUP_WIDTH` removed or replaced; module declaration
  for `icons`.
- `src/ui/tests/`: headless egui tests for this change.

## Behavior that must not change

- `ApplicationAction` values emitted by every control, including
  `SetSearch`, `SetCategory`, `SetDriveFilter`, `SetMonthFilter`,
  `ClearFilters`, `RequestFullRescan`, `ChooseAll`, and `RequestCustomPicker`.
- Filter matching, mode-based categories, the drive list, and month validation.
- Scan enablement: `scan_controls_disabled()`, and the Rescan enablement from
  `scan_menu::scan_menu_items`.
- Target display text and the stored `ScanTarget`.
- Public module paths and `crate::` imports.

## Error handling

- The `month_filter_error` message keeps its existing placement below the
  controls.
- Long target paths are truncated for display only. The full path is in the
  tooltip, and the state keeps the original path.

## Testing

- Headless egui tests in `src/ui/tests/`. They check:
  - labels are left of their controls;
  - the target chip is hidden below 768 px and shown at or above it;
  - the chip tooltip contains the full target path;
  - the existing actions are still emitted for search, combo selections,
    `Clear all filters`, and the scan menu items.
- Tests check layout order and visibility only, not exact pixel values.
- Full validation (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`) runs on a machine with Rust installed. This machine has no Cargo.
- Visual check at 1280 px and 440 px against the prototype. It covers filter
  alignment, the scan group frame, the chip and tooltip, the Scan menu, and that
  Part 1 and Part 3 are unchanged.
