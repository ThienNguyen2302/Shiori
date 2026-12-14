# Drive-rooted Folder Tree Design

## Status and relationship to other documents

Status: approved for implementation (revision 2, 2026-12-13). Revision 2 fixes
the data flow, the exact index and tree interfaces, and the test list. The
no-full-load rule is final: the tree is built from SQLite-aggregated folder
summaries and paginated child pages, never from every matching `Entry`.

This spec covers the Folder Tree in the results area. It is separate from the
[Scan Flow UX Revision](./2026-12-09-scan-flow-ux-design.md), which covers the
scan controls, progress popup, and responsive control layout. It builds on the
index and tree guarantees in the
[integration design](./2026-12-04-rustyfiles-shiori-integration-design.md).
Those guarantees remain in force: the SQLite index is the source of truth, only
verified scopes are reconciled, and original files are never modified.

## Goals

- Anchor every Folder Tree path at its drive root (`C:\`, `D:\`) and show each
  intermediate ancestor as a folder node.
- Merge later scans of sibling, ancestor, or nested folders on the same drive
  into the existing tree without rescanning the whole drive or dropping
  existing branches.
- Expand the ancestors of scanned targets and visible results so their
  contents are visible right away, while keeping user-collapsed nodes
  collapsed.
- Keep the tree responsive, with bounded labels and full-path tooltips.
- Keep memory bounded: egui state must not hold every indexed entry.

## Tree shape

Each path is anchored at its drive root. For example,
`C:\Users\HP\Screenshots\a.png` appears as:

```
C:\
└─ Users
   └─ HP
      └─ Screenshots
         └─ a.png
```

A node is identified by its normalized path key (`path_key` in
[paths.rs](../../../src/paths.rs)), so case differences in Windows paths do not
create duplicate nodes. A folder node is created once, however many scopes
reach it.

## Scope and data source

- The tree covers every entry that matches the active mode and filters
  (`whole_filtered`), not only the current page of rows.
- Egui state never holds every matching `Entry`. The index is read through two
  queries:
  - `folder_summaries`: one `FolderSummary` per folder that directly contains
    a matching file, plus each of its ancestors, with a recursive matching file
    count. SQLite groups matching rows by `parent_path`, and Rust expands the
    result to ancestors. Memory scales with distinct folders, not entries.
  - `folder_children`: one page of the direct matching file rows of one
    expanded folder, paginated with `QueryFilter` (`limit`/`offset`).
- The UI requests child pages only for expanded folders.
- Pagination applies to child rows only. The folder skeleton is complete for
  the filter, so moving to another page never drops an ancestor of a visible
  branch.

## Interfaces

These signatures are the contract between `src/index.rs`, `src/folder_tree.rs`,
and `src/ui.rs`.

```rust
// src/index.rs
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FolderSummary {
    pub path: PathBuf,       // display path, original casing from a matching entry
    pub path_key: Vec<u8>,   // path_key(&path): identity for merging and lookup
    pub matching_files: u64, // matching files in this folder and all descendants
}

impl Index {
    // Ignores filter.limit and filter.offset.
    pub fn folder_summaries(&self, filter: &QueryFilter)
        -> Result<Vec<FolderSummary>, IndexError>;

    // Direct matching files of `folder` only. Uses filter.limit and filter.offset.
    pub fn folder_children(&self, filter: &QueryFilter, folder: &Path)
        -> Result<QueryPage, IndexError>;
}
```

- A private `filter_predicate(filter) -> Result<(String, Vec<Value>), IndexError>`
  is extracted from `Index::query`. It keeps the mode, search, category, drive,
  parent-folder, and modified-month clauses and the `modified_month` validation.
  `query`, `folder_summaries`, and `folder_children` all use it.
- `folder_children` adds `parent_path = ?` with `path_key(folder)`.
- `folder_summaries` runs `SELECT parent_path, MIN(full_path), COUNT(*) ... GROUP BY parent_path`
  in one read transaction. Each group's display folder is `MIN(full_path)`'s
  parent. Ancestors are added in Rust, and their counts are summed.

```rust
// src/folder_tree.rs
pub struct FolderTreeNode {
    pub path: PathBuf,
    pub name: OsString,
    pub matching_files: u64, // recursive, from FolderSummary
    pub folders: Vec<FolderTreeNode>,
    pub files: Vec<Entry>,   // loaded direct children only (a page)
}

pub fn build_folder_tree(summaries: &[FolderSummary], child_pages: &[Entry])
    -> Vec<FolderTreeNode>;
```

- `build_folder_tree` creates one root per drive, keyed by `path_key`. Each
  summary creates its node and any missing ancestor nodes (count 0 if no
  summary). Each child page entry attaches to the node for
  `path_key(entry.parent_folder)`.
- The old `build_folder_tree(&[Entry])` and `FolderTreeNode::file_count()` are
  removed. Callers use `matching_files`.
- Merging is by construction. After a scan commits, the UI requeries
  `folder_summaries`, which already covers every drive and scope, so a second
  scope on the same drive adds to the existing skeleton. No separate merge
  function is needed.

```rust
// src/ui.rs
fn expand_ancestors_for_paths(&mut self, paths: &[PathBuf]);
```

- Inserts the `path_key` of each path and each of its ancestors up to the
  drive root into `expanded_folders`.
- Refresh loads `folder_summaries` for the active filter, then one child page
  for each expanded folder. Child pages are stored in
  `folder_child_pages: HashMap<Vec<u8>, Vec<Entry>>`, with totals in
  `folder_child_totals: HashMap<Vec<u8>, u64>`.
- `ApplicationAction::LoadMoreFolderChildren(PathBuf)` loads the next child page
  for one folder.

## Merging

- A successful scan of a folder on a drive adds its entries and their
  ancestors to the existing skeleton. Existing branches on that drive stay in
  place.
- A scan of a parent folder that contains already-indexed children updates the
  verified scope only. It does not remove sibling branches outside the scope.
- Rescanning a folder replaces only that folder's verified scope under the
  existing reconciliation rules.
- Entries in an unverified location keep their branch and are not removed by
  the merge.

## Auto-expansion (`scan_and_filter_paths`)

- After a scan commits, the scanned target and each of its ancestors up to the
  drive root expand, so the target's contents are visible immediately.
- When a filter changes, the ancestors of the parent folder of every visible
  result expand.
- Expansion does not run on a page change or on a refresh that affects an
  unrelated scope.
- A node the user collapsed stays collapsed through unrelated refreshes and
  page changes.
- Switching modes clears the expansion state, as it does today.

## Labels and width

- Folder and file labels are bounded to their cells and truncated with an
  ellipsis.
- Each truncated label shows its complete path in a hover tooltip.
- The actionable path is always the original path. Display text is never used
  to open, reveal, or reconcile a file.
- At narrow widths, the name column keeps the most space. Size, Modified, and
  Type compact or hide first, following the responsive rules in the scan-flow
  spec.

## Safety rules

- Merging never removes entries from a location that was not verified in the
  current scan.
- Tree state changes never write to the index. They are read-only views.
- Cancelled scans commit nothing, so they add nothing to the tree.

## Verification

Add focused tests with these names:

- `folder_tree.rs` (`#[cfg(windows)]`):
  - `summary_chain_anchors_every_ancestor_at_drive_root`: one leaf summary for
    `C:\Users\HP\Screenshots` yields root `C:\`, then `Users`, `HP`, and
    `Screenshots` with `matching_files` 1.
  - `second_scope_on_same_drive_keeps_first_branch`: summaries for
    `C:\Users\HP\Documents` and `C:\Users\HP\Screenshots` give one `HP` node
    with both children and `matching_files` 3.
  - `case_variant_summaries_dedupe_by_path_key`: `C:\Users\HP\Screenshots` and
    `c:\users\hp\Documents` give one `HP` node.
  - `child_page_attaches_files_to_their_folder_node`: a child page entry
    appears in `files` of its parent folder only.
- `tests/index.rs`:
  - `folder_summaries_count_recursive_matching_files_per_mode`: media and docs
    rows under `C:\Photos` produce different summaries per mode, with recursive
    counts (`C:\` and `C:\Photos` both count the nested file).
  - `folder_children_return_direct_files_only_and_page`: three direct files and
    one nested file; `limit` 2 returns 2 with `total` 3, `offset` 2 returns 1,
    and the nested file is excluded.
  - `folder_children_respect_category_filter`.
- `ui.rs` (`ui::tests`):
  - `scan_completion_expands_target_and_its_ancestors`.
  - `filter_change_expands_ancestors_of_visible_results`.
  - `unrelated_refresh_keeps_user_collapsed_folder_collapsed`.
  - `page_change_does_not_reexpand_collapsed_folder`.

Manual checks on Windows:

- Scan `C:\Users\<name>\Screenshots`, then a sibling and a nested folder on
  `C:\`. The tree stays anchored at `C:\`, earlier branches remain, and the
  scanned and filtered ancestors are expanded.
- Collapse a folder, then run an unrelated scan on another drive. The folder
  stays collapsed.
- At narrow widths, long labels truncate, and the full path appears on hover.
- The tree header reads "The tree reflects every file matching the current
  mode and filters." It no longer says "this filtered page".
