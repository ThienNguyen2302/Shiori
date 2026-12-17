# Results Row Context Menu Design

## Goal

Move the four item-level actions out of the results toolbar and into a
right-click context menu on file rows in the folder tree and the flat list.

## Scope

- `src/ui.rs` only, plus section 3 of
  `docs/superpowers/specs/2026-12-14-egui-toolbar-layout-design.md`, which
  describes the old toolbar actions. No changes to `src/scan_menu.rs`,
  `src/theme.rs`, elevation, indexing, or filtering.
- Folder rows in the tree are out of scope. They keep their current behavior.

## Design

### Toolbar

`draw_results_toolbar` keeps only:

- **Left:** the `Folder Tree` / `Flat List` view toggle.
- **Right:** `Previous` -> `page_summary` -> `Next`, unchanged.

The `Open`, `Open with…`, `Open containing folder`, and
`Rescan selected folder` buttons and the separator after the view toggle are
removed.

### Shared row menu

One helper in `src/ui.rs` draws the four actions. It is attached in
`draw_file_name_cell`, which is shared by `draw_folder_tree` and
`draw_flat_list`, so each file row gets exactly one menu. The existing
file-name menu is replaced by this helper.

Enabled conditions match the toolbar exactly:

| Action | Enabled when |
| --- | --- |
| `Open` | `selection.is_some() && !scan_controls_disabled()` |
| `Open with…` | `selection.is_some() && !scan_controls_disabled()` |
| `Open containing folder` | `selection.is_some() && !scan_controls_disabled()` |
| `Rescan selected folder` | `selection.is_some() && !scan_controls_disabled() && pending_scan_target.is_none()` |

Dispatch on click:

1. If the row is not already selected (`result_selected` is false), dispatch
   `SelectResult(entry.full_path)`.
2. Dispatch the action: `OpenSelectedFile`, `OpenSelectedWith`,
   `OpenSelectedFolder`, or `RequestFolderRescan`.
3. Close the menu.

Actions are dispatched in order, so `RequestFolderRescan` uses the clicked
row's parent folder.

Double-click-to-open is unchanged.

## Invariants

- Every action keeps its existing `ApplicationAction` and enabled condition.
- Folder rows keep their current click and expand/collapse behavior.

## Testing

Existing logic is unchanged, so no new automated tests. Verification is
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
`cargo test`. A manual right-click check is still needed in the running app.
