# Folder Tree Breadcrumb Labels Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Render compacted Folder Tree paths as muted-separator breadcrumbs while preserving full-path tooltips and existing tree behavior.

**Architecture:** Keep the existing tree and compact-chain logic in `src/ui/results.rs`, changing only the displayed label and its Name-cell layout. Use egui `LayoutJob` sections for normal folder names and muted separators, and extend the existing headless renderer tests to assert the visible contract without changing application state or shared styles.

**Tech Stack:** Rust, egui 0.31.1, Cargo unit tests.

## Global Constraints

- Keep changes limited to `src/ui/results.rs` and `src/ui/tests/results_layout.rs`.
- Do not modify Part 1, Part 2 (`controls.rs`, `controls_style.rs`, or `controls_layout.rs`), `theme.rs`, dialogs, business logic, widget/ScrollArea/table IDs, or two-axis scrolling.
- Keep underlying paths and action payloads unchanged; use `node.path` for folder tooltips.
- Keep connector guides paint-only and preserve the existing caret and folder-button hit targets.
- Exercise the layout at 1280, 900, 760, and 440 logical px.

---

### Task 1: Add failing breadcrumb layout tests and implement the bounded rendering

**Files:**
- Modify: `src/ui/tests/results_layout.rs`
- Modify: `src/ui/results.rs`

**Interfaces:**
- Consumes: Existing `compact_folder_chain`, `draw_tree_node`, `draw_styled_cell`, `RESULTS_MUTED`, `initialized_state`, `render`, and text-position helpers.
- Produces: Compacted tree labels displayed with ` > ` separators, muted separator sections, left-aligned text, right-aligned folder counts, and full-path hover text; regression tests cover these properties at all requested widths.

- [ ] **Step 1: Add the regression test before changing the renderer**

Add a headless test using `initialized_state()` with `ResultsView::FolderTree`, rendering at `[1280.0, 900.0, 760.0, 440.0]`. From the resulting `Shape::Text` records, identify a compacted folder label containing `" > "` and assert it contains the fixture’s nested folder name. Inspect that text shape’s `galley.job.sections` and assert the section covering `" > "` uses `RESULTS_MUTED`.

Assert the breadcrumb's text origin is left-aligned at the Name-cell label start after the existing caret/indent rather than centered in the remaining Name-cell space. Assert the matching-file count's right edge is at the Name-cell right padding and does not cross the next visible column. For each width, assert the breadcrumb and summary remain inside their clipped cell bounds.

Exercise hover on the compacted folder button using its rendered text position. Advance egui input time beyond the tooltip delay and assert the full fixture folder path appears in the resulting tooltip text. Do not invoke application actions from this test.

- [ ] **Step 2: Run the focused test and confirm it detects the current behavior**

Run: `cargo test results_layout`

Expected: The new breadcrumb and full-path-tooltip assertions fail against the current raw-separator/generic-tooltip renderer. If test compilation stops before compiling Shiori because `link.exe` is unavailable, record that toolchain blocker; do not treat it as a behavioral test result.

- [ ] **Step 3: Change compacted display separators without changing paths**

In `compact_folder_chain`, join display segments with `" > "` instead of `std::path::MAIN_SEPARATOR`. Keep the returned deepest `FolderTreeNode` and its `PathBuf` unchanged.

Build the folder button text as an `egui::text::LayoutJob`: append each folder-name segment with the existing strong text format and append each `" > "` segment with `RESULTS_MUTED`. Pass that job to the existing width-constrained, truncating button so breadcrumb text cannot extend beyond the Name cell.

- [ ] **Step 4: Align the breadcrumb and count within the existing Name cell**

Keep the existing indentation, guide drawing, caret button, and 4 px post-caret spacing. Set `LayoutJob.halign` to `egui::Align::Min`; the existing cell child uses a left-to-right layout, which keeps the button text at the leading edge of its fixed-width area. Continue reserving count width before sizing the breadcrumb button; allocate that reserved width with `egui::Layout::right_to_left(egui::Align::Center)` so the count's right edge aligns with the cell's inner right padding.

Keep the count text as `N matching file(s)`, keep its existing muted color and size, and do not change any button response or action emission.

- [ ] **Step 5: Preserve the full path in the folder hover tooltip**

Replace the generic folder-button hover text with the full path from `node.path` using its display representation. Keep `SelectTreeFolder(node.path.clone())` and `ToggleTreeFolder(node.path.clone())` unchanged.

- [ ] **Step 6: Run focused formatting and layout tests**

Run:

```text
cargo fmt --check
cargo test results_layout
```

Expected: Formatting is clean and the focused results-layout suite passes, including all four widths. If the test command is still blocked by the missing MSVC linker, report that exact limitation rather than claiming the tests passed.

- [ ] **Step 7: Review the scoped diff**

Run:

```text
git diff --check
git status --short
```

Expected: Only `src/ui/results.rs` and `src/ui/tests/results_layout.rs` contain implementation changes; no Part 1, Part 2, theme, dialog, business-logic, ID, or scrolling changes are present.

### Final verification when the Rust/MSVC toolchain is available

Run:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Confirm all commands succeed before reporting completion. Keep any unrelated pre-existing worktree changes untouched.
