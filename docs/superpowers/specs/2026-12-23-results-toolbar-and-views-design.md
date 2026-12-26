# Results Toolbar and Views Design

## Goal and scope

Restyle Part 3 of the results module to match the results toolbar, Folder Tree,
and Flat List portions of `shiori_desktop_ui_prototype.html`. Keep the existing
egui renderer, selection state, query behavior, actions, and two-axis scrolling.
Do not change Part 1, Part 2, dialogs, `theme.rs`, or business logic.

The only feature addition is exposing the three existing selected-item actions
in the results toolbar: Open, Open containing folder, and Rescan selected
folder. Sorting is not present in the prototype or current app, so this design
does not add it.

## Approach

Refine the current `results.rs` renderer with concise results-only styling and
layout helpers. This is the smallest change and avoids global theme changes,
new dependencies, changes to widget identity, or a broad table rewrite.

## Results toolbar

- Style the toolbar as a compact slate surface with a subtle lower border,
  prototype-like small typography, and restrained dividers.
- Keep the Folder Tree / Flat List segmented switch on the left. Add the three
  action buttons beside it, dispatching the existing
  `OpenSelectedFile`, `OpenSelectedFolder`, and `RequestFolderRescan` actions.
- Enable actions only when a result is selected and scan controls are enabled;
  Rescan also respects the existing pending scan-target restriction. Keep the
  context menu and its behavior unchanged.
- Keep `page_summary` as the count-plus-page summary and preserve Previous /
  Next behavior. Do not duplicate counts or add sorting.
- Retain the current wide split-row layout. Below its existing split threshold,
  stack the summary/pagination below the left group; wrap the left controls at
  narrow widths so the 440 px layout has no clipped or orphaned right-edge
  controls. Keep the prototype's compact action spacing and suppress a vertical
  divider when groups wrap.

## Folder Tree and Flat List

- Preserve the `scanned_results`, `shiori_folder_tree`, and
  `shiori_result_grid` IDs, existing tree construction, expansion, pagination,
  selection, context menus, and interaction responses.
- Use a compact slate header with a crisp bottom stroke; compact rows with
  prototype-like padding, light separators, subtle zebra and hover fills, and a
  distinct selected fill. Keep all result-specific styling local to Part 3.
- In Folder Tree, keep depth-based indentation, align the caret and file marker
  in the name cell, and draw subtle connector guides without changing hit
  targets. Long names are truncated, with the full actionable path available
  through the existing hover behavior.
- In Flat List, order columns as Name, Folder, Size, Modified, Type. Use a
  flexible name column and constrained metadata/folder columns; truncate long
  names and folders while retaining full paths in hover text. Keep size/date
  values aligned and non-wrapping.
- Use prototype logical viewport breakpoints: Size at 820 px, Modified at
  960 px, Type at 740 px, and Flat List Folder at 780 px. Thus 1280 px shows
  all columns; 900 px hides Modified; 760 px shows Type but not Size or Folder;
  and 440 px shows only Name.
- Emit each row's visible cells in the same order as its visible headers,
  including tree folder summary rows, so hidden columns cannot shift alignment.
- Keep `ScrollArea::both` and its current ID so content that exceeds the
  viewport remains smoothly scrollable in both directions.

## Styling boundaries

Use local result styling values based on the prototype's slate/sky palette
(slate surface/header, slate dividers, white rows, light zebra/hover, and
sky-tinted selection). Use compact row/header spacing and one-pixel divider
strokes. Do not alter global theme tokens or Part 2 shared style helpers.

## Tests

Add focused headless egui layout tests in a new results-layout test file attached
from the results module. Exercise both views and the toolbar at 1280, 900, 760,
and 440 logical px. Assert:

- toolbar controls stay within their content clip and wrap cleanly;
- visible columns match the responsive breakpoints;
- header and data-cell horizontal positions align, including folder summary
  rows in Folder Tree;
- long names and paths do not overlap neighboring columns or exceed their
  allocated cell bounds;
- selected/unselected action controls preserve the existing enabled-state
  rules.

Tests must not alter Part 2 test files or introduce a new test dependency.

## Verification

On a machine with the Rust/MSVC toolchain, run:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Confirm visually against the prototype at the four specified widths, including
both result views, selection, long text, and continued horizontal/vertical
scrolling.
