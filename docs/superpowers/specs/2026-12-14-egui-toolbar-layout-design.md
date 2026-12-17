# egui Toolbar Layout Reorganization Design

## Goal

Reorganize the layout structure and spacing of the Shiori egui UI so its spatial
hierarchy matches `shiori_desktop_ui_prototype.html`. Colors, borders, rounding,
and visual polish are deferred to a later pass.

## Scope

In scope:

- The filter and scan row in `draw_scan_filter_bar` (`src/ui.rs`).
- A new folder-scope strip beneath the filter row.
- The results action bar in `draw_results_toolbar` (`src/ui.rs`).
- Column spacing in the folder tree and flat list grids (`draw_folder_tree`,
  `draw_flat_list`).

Out of scope:

- Colors, borders, rounding, and fonts (`src/theme.rs` is unchanged).
- The top-bar privilege pill and any new active-target chip.
- New dependencies.
- Scanning, elevation (`runas`), indexing, filtering, and tree behavior.
- `src/scan_menu.rs` logic and its tests.

## Layout

### 1. Filter and scan row

The row is split into two zones when there is enough width.

- **Left cluster (filters):** search input (`Name, extension, or path`, about
  200 px wide), `Type`, `Drive`, `Month` (`YYYY - MM`), and `Clear all filters`.
  Use horizontal wrapping so controls are never squeezed below their minimum
  widths.
- **Right cluster (scan control):** a fixed-width group (about 320 px) that holds
  the active scan target label and the single `Scan ▾` menu button. `Rescan` stays
  inside the menu, as agreed in
  `docs/superpowers/specs/2026-12-14-prototype-visual-alignment-design.md`. There
  is no standalone `Rescan` button.

The layout is built by a helper, `draw_split_row`, which takes the two closures
and a right-cluster width:

- If available width is at least `SPLIT_ROW_MIN_WIDTH` (760 px), the left
  cluster is placed in an `allocate_ui` sized to the remaining width. The right
  cluster is placed with `right_to_left` alignment.
- Otherwise the clusters are placed in separate vertical rows. The left cluster
  keeps its own wrapping behavior, while the right cluster is aligned to the
  right edge and remains a single unit.

Because `right_to_left` lays items out in reverse, the scan group uses an inner
`horizontal` to keep the target label first and the `Scan ▾` button immediately
after it. The label remains visible and truncated at all widths, with the full
path available on hover. The group does not wrap its target and button onto
separate lines.

The 320 px scan-group reservation leaves 162 px for the button after the
150 px target label and the 8 px horizontal item spacing configured in
`src/theme.rs`. The short menu-button label and its padding must fit within that
remaining space; confirm the rendered fit at normal and narrow widths.

### 2. Folder-scope strip

The folder label and actions move out of the filter row into a thin strip below
it. Preserve their current rendering and enabled conditions exactly:

| Control | Shown when | Enabled when |
| --- | --- | --- |
| `Use selected folder` | always | `selection.is_some() && !scan_controls_disabled()` |
| Current folder label (`All folders` when there is no filter) | always | always |
| `Open folder` | `parent_filter.is_some()` | `!scan_controls_disabled()` (unchanged) |
| `Clear folder` | `parent_filter.is_some()` | always (unchanged) |

The strip remains present because the existing `Use selected folder` button and
current-folder label are always rendered. It is separate from the main
filter/scan row so its controls do not crowd the filters.

### 3. Results action bar

`draw_results_toolbar` becomes a split row.

- **Left:** the `Folder Tree` / `Flat List` view toggle. The item actions
  `Open`, `Open with...`, `Open containing folder`, and
  `Rescan selected folder` moved to the right-click menu on file names in both views.
- **Right:** `Previous`, the `page_summary` label, and `Next`. The separator
  before `Previous` is removed. Pagination uses one inner `horizontal` group so
  its three controls stay together when the toolbar wraps at narrow widths. Its
  reserved width is about 300 px.

### 4. Tables

Both `egui::Grid`s (`shiori_folder_tree` and `shiori_result_grid`) get
`.spacing([16.0, 6.0])`. Existing width breakpoints for Size, Modified, Type,
and Folder columns stay as they are.

## Invariants (must not change)

- Every `ApplicationAction` dispatched today is still dispatched from the same
  control, under the same conditions.
- The folder-action conditions in the table above match the current code exactly.
- `month_filter_error` is still shown below the filter controls, in error color.
- Pagination, drive-rooted tree anchoring, `path_key` merging, and expand and
  collapse state are unchanged.
- No new fonts, dependencies, or scan or index behavior.

## Constants

Added in `src/ui.rs` next to the existing `TREE_INDENT`:

- `SPLIT_ROW_MIN_WIDTH: f32 = 760.0`
- `SCAN_GROUP_WIDTH: f32 = 320.0`
- `RESULTS_PAGINATION_WIDTH: f32 = 300.0`

The widths are estimates. They may need tuning once the UI is run.

## Validation plan

This is the step to run after the user approves implementation.

1. `cargo fmt` and then `cargo fmt --check`.
2. `cargo clippy --all-targets -- -D warnings`.
3. `cargo test`. No new tests are planned, because this is layout-only. Add a
   test only if a pure helper with real logic is introduced.
4. Static cross-check against `shiori_desktop_ui_prototype.html`:
   - Filter/scan bar structure (`shiori_desktop_ui_prototype.html` lines 134–139):
     the wrapped filter cluster sits left and the grouped scan control sits
     right.
   - Scan group (`shiori_desktop_ui_prototype.html` lines 222–249): the target
     display precedes the `Scan ▾` button; the target truncates and exposes its
     full value through the title tooltip.
   - Shiori intentionally keeps its target label visible at narrow widths,
     unlike the prototype's `hidden md:inline-flex` target chip.
   - Results bar: view toggle and item actions left, pagination right.
   - Table columns: consistent gaps across Name, Size, Modified, and Type.
5. Width checks, both by reading the layout code and, if possible, by running the
   app:
   - At 760 px and above, the split row is used.
   - Below 760 px, the left and right clusters occupy separate rows; at 640 px
     the scan target/button group and pagination group remain intact and
     right-aligned.
   - Record any mismatch with the prototype.

Limitation: the current tooling cannot render the egui window. Unless computer
use is enabled or the app is run by hand, the cross-check is code-level only.
Say so in the report.

## Open items

- The split threshold is 760 px, but the user asked for cross-checks at 640 px.
  The two are separate: 640 px is the narrow verification width, and 760 px is
  the point where the split row starts. Confirm this is acceptable.
- Width constants are estimates. Confirm them against the real rendered widths.
