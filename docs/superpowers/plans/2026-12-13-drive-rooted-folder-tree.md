# Drive-rooted Folder Tree Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Anchor the Folder Tree at each drive root with intermediate ancestors, merge later scans on the same drive without dropping branches, and auto-expand the ancestors of active targets and results without loading every indexed entry into egui state.

**Architecture:** SQLite supplies a folder skeleton (distinct ancestor folders with file counts) for the active mode and filters, plus paginated child rows for expanded folders only. `src/folder_tree.rs` builds and merges drive-rooted nodes keyed by `path_key`. `src/ui.rs` owns the expansion state and triggers auto-expansion on a successful scan merge and on a filter change.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, Cargo, bundled `rusqlite`, existing `QueryFilter` and `path_key` helpers.

**Spec:** [`docs/superpowers/specs/2026-12-13-drive-rooted-folder-tree-design.md`](../specs/2026-12-13-drive-rooted-folder-tree-design.md)

## Global Constraints

- Every path is anchored at its drive root (`C:\`, `D:\`), and each intermediate ancestor is a folder node.
- Node identity uses `path_key` from `src/paths.rs`; never use lossy display text for identity, containment, or merging.
- A later scan on the same drive merges into the existing tree. Do not rescan the whole drive or drop existing branches.
- Auto-expansion runs only on a successful scan merge (for the scanned target) and on a filter change (for visible results). It does not run on a page change or on an unrelated scope's refresh.
- A user-collapsed node stays collapsed through unrelated refreshes and page changes. Mode switches clear expansion, as they do today.
- egui state holds only folder summaries and child rows for expanded folders, paginated through SQLite. Never load every entry into egui state.
- Folder and file labels are truncated within their cells with a full-path hover tooltip. The actionable path is always the original path.
- Do not stage or commit changes. Do not add dependencies.

## Review Focus

- The folder-summary query must be aggregated or paginated in SQLite and must respect the active mode and filters.
- Merging must not remove entries from a location that was not verified in the current scan.
- Expansion must not re-expand a node the user collapsed during an unrelated refresh or page change.

---

### Task 1: Summary-driven drive-rooted builder in `folder_tree.rs`

**Files:**
- Modify: `src/folder_tree.rs` (replace the entry-driven builder with a summary-driven one; tests `#[cfg(windows)]`, matching the existing module)

**Interfaces (from the spec):**
- Consumes: `FolderSummary` (defined in Task 2 in `src/index.rs`; import it here as `crate::index::FolderSummary`), `Entry`, `path_key`, `drive_root`.
- Produces: `build_folder_tree(summaries: &[FolderSummary], child_pages: &[Entry]) -> Vec<FolderTreeNode>` and `FolderTreeNode { path, name, matching_files, folders, files }`.

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `src/folder_tree.rs`. Keep the existing `entry` helper:

```rust
fn summary(path: &str, matching_files: u64) -> FolderSummary {
    let path = PathBuf::from(path);
    FolderSummary {
        path_key: path_key(&path),
        path,
        matching_files,
    }
}

#[test]
fn summary_chain_anchors_every_ancestor_at_drive_root() {
    let tree = build_folder_tree(&[summary(r"C:\Users\HP\Screenshots", 1)], &[]);
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].path, PathBuf::from(r"C:\"));
    let users = &tree[0].folders[0];
    assert_eq!(users.name, "Users");
    let hp = &users.folders[0];
    assert_eq!(hp.name, "HP");
    let screenshots = &hp.folders[0];
    assert_eq!(screenshots.name, "Screenshots");
    assert_eq!(screenshots.matching_files, 1);
}

#[test]
fn second_scope_on_same_drive_keeps_first_branch() {
    let tree = build_folder_tree(
        &[
            summary(r"C:\Users\HP\Documents", 2),
            summary(r"C:\Users\HP\Screenshots", 1),
        ],
        &[],
    );
    let hp = &tree[0].folders[0].folders[0];
    assert_eq!(hp.folders.len(), 2);
    assert_eq!(hp.matching_files, 3);
}

#[test]
fn case_variant_summaries_dedupe_by_path_key() {
    let tree = build_folder_tree(
        &[
            summary(r"C:\Users\HP\Screenshots", 1),
            summary(r"c:\users\hp\Documents", 1),
        ],
        &[],
    );
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].folders[0].folders.len(), 1);
}

#[test]
fn child_page_attaches_files_to_their_folder_node() {
    let tree = build_folder_tree(
        &[summary(r"C:\Photos", 1), summary(r"C:\Photos\Trips", 1)],
        &[entry(r"C:\Photos\one.jpg")],
    );
    let photos = &tree[0].folders[0];
    assert_eq!(photos.files.len(), 1);
    assert!(photos.folders[0].files.is_empty());
}
```

Adapt `entry` and `summary` to the module's existing imports (`path_key` from `crate::paths`, `FolderSummary` from `crate::index`). Drop the `#[cfg(windows)]` gate only if the module already drops it.

- [ ] **Step 2: Implement the builder**

- Change `FolderTreeNode`: rename the recursive count to `matching_files: u64`, and remove `file_count()`.
- Replace `build_folder_tree(entries)` with `build_folder_tree(summaries, child_pages)`:
  1. For each summary, insert its ancestor chain (`ancestor_chain`) with the summary's count on the summary's own node. Missing ancestors get count 0 unless a summary sets them.
  2. For each child page entry, find or create the node for `path_key(&entry.parent_folder)` through the same chain, and push the entry onto `files`.
  3. Sort folders by `path_key`, as `sort_folders` does today.
- Keep node identity by `path_key`. Never use display text for identity.

- [ ] **Step 3: Verification (requires Rust on Windows; not run on this machine)**

```powershell
cargo test --lib folder_tree
```

Expected: the four new tests and the existing tree tests pass after their call sites are updated in Task 3.


---

### Task 2: Folder-summary and child-page queries in `index.rs`

**Files:**
- Modify: `src/index.rs` (`FolderSummary`, `filter_predicate`, `folder_summaries`, `folder_children`)
- Test: `tests/index.rs`

**Interfaces:** exactly as in the spec's Interfaces section.

- [ ] **Step 1: Write the failing query tests**

In `tests/index.rs`, using the file's existing fixtures for inserting entries through `reconcile`:

- `folder_summaries_count_recursive_matching_files_per_mode`: insert media `C:\Photos\a.jpg`, `C:\Photos\Trips\b.jpg`, and docs `C:\Photos\x.docx`. Media summaries give `C:\` = 2 and `C:\Photos` = 2, with `C:\Photos\Trips` = 1 and no docs-only folder. Docs summaries contain only `C:\` and `C:\Photos` with count 1.
- `folder_children_return_direct_files_only_and_page`: three direct media files in `C:\Photos` plus one in `C:\Photos\Trips`. `limit` 2 at `offset` 0 returns 2 entries with `total` 3. `offset` 2 returns 1 entry. The nested file never appears.
- `folder_children_respect_category_filter`: with `category` set to `Image`, only image children return.

- [ ] **Step 2: Implement `filter_predicate`**

- Move the clause building out of `Index::query` into `fn filter_predicate(filter: &QueryFilter) -> Result<(String, Vec<Value>), IndexError>`. Keep the `modified_month` validation in it.
- `query` uses the returned predicate unchanged. Its existing tests must still pass.

- [ ] **Step 3: Implement `folder_summaries`**

- In one `Transaction::new_unchecked(..., Deferred)`, run `SELECT parent_path, MIN(full_path), COUNT(*) FROM entries WHERE <predicate> GROUP BY parent_path`. The `entries_mode_parent` index covers the mode and parent.
- For each group, take the display folder from `MIN(full_path)` via `Path::parent()`. Insert its `path_key` and then each ancestor's `path_key` in a `HashMap`, adding the group's count to every node on the chain. Chains use `Path::ancestors()`, and display paths keep the original casing of the sample entry.
- Return the values as `Vec<FolderSummary>` sorted by `path_key`.
- Do not return a row for a path that is only an ancestor of a folder that has no matching file. Ancestors that have a matching descendant are returned.

- [ ] **Step 4: Implement `folder_children`**

- Build the predicate with `filter_predicate`, then add `parent_path = ?` with `path_key(folder)`.
- Reuse the existing count and paged `SELECT` from `query`, keeping `ORDER BY path_key ASC LIMIT ? OFFSET ?`. Return `QueryPage`.
- Extract the shared count-and-page helper from `query` so both paths use the same code. Do not duplicate the SQL.

- [ ] **Step 5: Verification (requires Rust on Windows; not run on this machine)**

```powershell
cargo test --test index
```

Expected: all index tests pass, including the three new tests and the existing `query` tests.


---

### Task 3: Folder-tree state, loading, and auto-expansion in `ui.rs`

**Files:**
- Modify: `src/ui.rs` (new state fields, refresh loading, `LoadMoreFolderChildren`, `expand_ancestors_for_paths`, expansion triggers, `draw_folder_tree` text and call site, and the existing `build_folder_tree` call sites at about lines 2189, 2453, and 3384)

**Interfaces:** the spec's `ui.rs` section. Existing helpers `folder_is_expanded` and `toggle_folder_expanded` (about lines 260–267) and `expanded_folders` (about line 200) stay.

- [ ] **Step 1: Write the failing reducer tests in `ui::tests`**

- `scan_completion_expands_target_and_its_ancestors`: after `expand_ancestors_for_paths(&[C:\Users\HP\Screenshots])`, `folder_is_expanded` is true for `C:\`, `C:\Users`, `C:\Users\HP`, and `C:\Users\HP\Screenshots`.
- `filter_change_expands_ancestors_of_visible_results`: after a filter change with a visible result in `D:\Music\Live`, the ancestors of `D:\Music\Live` are expanded.
- `unrelated_refresh_keeps_user_collapsed_folder_collapsed`: toggle `C:\Users\HP` to collapsed. Then complete a scan of `D:\Music`. `C:\Users\HP` stays collapsed.
- `page_change_does_not_reexpand_collapsed_folder`: collapse a folder, move to the next page, and confirm it stays collapsed.

Reuse the file's existing test app construction helpers.

- [ ] **Step 2: Implement the state and loading**

- Add `folder_summaries: Vec<FolderSummary>`, `folder_child_pages: HashMap<Vec<u8>, Vec<Entry>>`, and `folder_child_totals: HashMap<Vec<u8>, u64>` to the app state.
- In the refresh path that runs when a query is invalidated, call `index.folder_summaries(&filter)`. Then call `index.folder_children(&filter, folder)` for each expanded folder, with that folder's `limit` and `offset`. Store each page and total.
- Add `ApplicationAction::LoadMoreFolderChildren(PathBuf)`. It increases that folder's offset by one page, then loads that folder's next page.
- Remove the separate page-based tree input. `draw_folder_tree` builds from `build_folder_tree(&state.folder_summaries, &loaded_child_entries)`.

- [ ] **Step 3: Implement `expand_ancestors_for_paths`**

- For each path, insert `path_key` of the path and each ancestor up to its drive root into `expanded_folders`.
- Call it from two places only:
  1. On scan completion for the scanned target, with `&[scan_target]`.
  2. When a filter changes (`invalidate_query` triggered by a filter change), with the parent folder of each visible result.
- Do not call it on a page change or on a refresh for an unrelated scope.

- [ ] **Step 4: Update the copy and call sites**

- Change the tree note from "reflects this filtered page" to "The tree reflects every file matching the current mode and filters." (about line 2190).
- Update the test call sites at about lines 2453 and 3384 to the new `build_folder_tree(summaries, child_pages)` signature.

- [ ] **Step 5: Verification (requires Rust on Windows; not run on this machine)**

```powershell
cargo test --lib ui::tests
cargo test --lib folder_tree
```

Expected: all new reducer tests and the updated existing tests pass.


---

### Task 4: Full verification and documentation

**Files:**
- Modify: `README.md` (Folder Tree section)

- [ ] **Step 1: Update the README Folder Tree section**

Describe the drive-rooted anchoring, merging of later scans on the same drive, and auto-expansion of scanned and filtered ancestors.

- [ ] **Step 2: Run the full verification**

Run:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: formatting and clippy pass, and all tests pass.

- [ ] **Step 3: Manual Windows checks**

1. Scan `C:\Users\<name>\Screenshots`, then a sibling and a nested folder on `C:\`. Confirm the tree stays anchored at `C:\`, earlier branches remain, and the scanned and filtered ancestors are expanded.
2. Collapse a folder, then run an unrelated scan on another drive. Confirm the folder stays collapsed.
3. At narrow widths, confirm long labels truncate and the full path appears on hover.
