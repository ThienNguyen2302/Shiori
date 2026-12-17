# Results Row Context Menu Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the four item actions (`Open`, `Open with…`, `Open containing folder`, `Rescan selected folder`) out of the results toolbar and into a right-click context menu on file rows in the folder tree and the flat list.

**Architecture:** `draw_file_name_cell` in `src/ui.rs` is shared by the tree and flat list. Right-clicking its existing menu target selects the file immediately; its menu dispatches the same actions as the toolbar. Selection also searches already-loaded tree entries, because those may not appear in the flat-list page. `draw_results_toolbar` keeps only the view toggle and pagination.

**Tech Stack:** Rust, `eframe`/`egui` (`response.context_menu`, `ui.close_menu`, `ui.add_enabled`).

## Global Constraints

- Change only `src/ui.rs` and section 3 of `docs/superpowers/specs/2026-12-14-egui-toolbar-layout-design.md`.
- Do not modify `src/scan_menu.rs`, `src/theme.rs`, elevation, indexing, or filtering.
- Keep every `ApplicationAction` variant and its dispatch unchanged.
- Folder rows in the tree keep their current behavior.
- This machine lacks Rust and Cargo. Do not run Cargo commands here; run the commands in Verification on another machine.
- Preserve the existing uncommitted edits in `src/ui.rs`. Do not commit changes unless separately requested.

## Selection and enabled conditions

The UI queues actions while drawing and dispatches them in order afterward. On a
secondary click, enqueue `SelectResult` immediately; on the following frame the
menu uses the selected row and the toolbar's original conditions. Until then,
disable its actions unless the current selection already matches that row.
The selection reducer must search both the current results page and already-loaded
tree entries, otherwise files outside the current flat-list page cannot be selected.

---

### Task 1: Remove item actions from the results toolbar

**Files:**
- Modify: `src/ui.rs:2387-2445` (`draw_results_toolbar`, left split-row closure)

**Interfaces:**
- Consumes: `ApplicationState::results_view`, `ApplicationState::page_index`, `ApplicationState::last_page_index()`, `page_summary(state)`, `draw_split_row`.
- Produces: `draw_results_toolbar(ui: &mut egui::Ui, state: &ApplicationState, actions: &mut Vec<ApplicationAction>)` with the same signature. The left side pushes only `SetResultsView`. The right side is unchanged.

- [ ] **Step 1: Replace the left closure contents**

In `src/ui.rs`, delete the block from `ui.separator();` through the end of the rescan button's `if` block, keeping the closing `});` of `ui.horizontal_wrapped`. The left closure should read:

```rust
        |ui, actions| {
            ui.horizontal_wrapped(|ui| {
                for (view, label) in [
                    (ResultsView::FolderTree, "Folder Tree"),
                    (ResultsView::FlatList, "Flat List"),
                ] {
                    if ui
                        .selectable_label(state.results_view == view, label)
                        .clicked()
                    {
                        actions.push(ApplicationAction::SetResultsView(view));
                    }
                }
            });
        },
```

This removes the `ui.separator();`, the `can_open` binding, the `Open`, `Open with…`, `Open containing folder`, and `Rescan selected folder` buttons. The right-hand pagination closure is untouched.

- [ ] **Step 2: Verify the toolbar no longer references the removed actions**

Run: `git --no-pager diff -U0 -- src/ui.rs`
Expected: the removed lines include `Open with the default app`, `Open with…`, `Open containing folder`, and `Rescan selected folder` within `draw_results_toolbar`. No new references to `can_open` remain in that function.

---

### Task 2: Add the shared row action menu

**Files:**
- Modify: `src/ui.rs:2643-2669` (`draw_file_name_cell`, its `response.context_menu` block)
- Modify: `src/ui.rs` (add `draw_item_actions_menu` directly after `draw_file_name_cell`)
- Modify: `src/ui.rs` (`ApplicationAction::SelectResult` reducer and its existing unit tests)

**Interfaces:**
- Consumes: `ApplicationState::scan_controls_disabled() -> bool`, `ApplicationState::pending_scan_target: Option<_>`, `ApplicationState::result_selected(&self, entry: &Entry) -> bool`, `ApplicationAction::{SelectResult(PathBuf), OpenSelectedFile, OpenSelectedWith, OpenSelectedFolder, RequestFolderRescan}`.
- Produces: `fn draw_item_actions_menu(ui: &mut egui::Ui, entry: &Entry, state: &ApplicationState, actions: &mut Vec<ApplicationAction>)`. Called only from `draw_file_name_cell`.

- [ ] **Step 1: Add a regression test for tree files outside the current results page**

Add this test in the existing `src/ui.rs` test module, near `state_with_selected_photo`:

```rust
#[test]
fn selecting_a_loaded_tree_file_outside_the_results_page() {
    let mut state = initialized_state(Mode::Media);
    let page_entry = entry(r"C:\Photos\page.jpg", Mode::Media, Category::Image);
    let tree_entry = entry(r"C:\Photos\Trip\tree.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![page_entry],
        total: 2,
    }));
    state.store_folder_child_page(
        &tree_entry.parent_folder,
        0,
        QueryPage {
            entries: vec![tree_entry.clone()],
            total: 1,
        },
    );

    state.reduce(ApplicationAction::SelectResult(tree_entry.full_path.clone()));

    assert_eq!(state.selection, Some(tree_entry));
}
```

On the Rust machine, run `cargo test selecting_a_loaded_tree_file_outside_the_results_page` before applying the reducer change and confirm the test fails; run it again after the change and confirm it passes.

- [ ] **Step 2: Resolve selections against loaded tree entries**

Replace the `SelectResult` reducer arm with:

```rust
            ApplicationAction::SelectResult(path) => {
                self.selection = self
                    .results
                    .iter()
                    .chain(
                        self.folder_child_pages
                            .values()
                            .flat_map(|page| page.entries.iter()),
                    )
                    .find(|entry| same_path(&entry.full_path, &path))
                    .cloned();
            }
```

This only looks up already-loaded entries; it does not change indexing, filtering,
or pagination.

- [ ] **Step 3: Select on right-click and replace the existing context menu**

In `draw_file_name_cell`, immediately after the existing `response.clicked()`
block and before the double-click block, add:

```rust
        if response.secondary_clicked() && !state.result_selected(entry) {
            actions.push(ApplicationAction::SelectResult(entry.full_path.clone()));
        }
```

Keep the existing click and double-click blocks unchanged. Replace this
`response.context_menu` block:

```rust
        response.context_menu(|ui| {
            let enabled = !state.is_busy();
            for (label, action) in [
                ("Open", ApplicationAction::OpenSelectedFile),
                ("Open with…", ApplicationAction::OpenSelectedWith),
                (
                    "Open containing folder",
                    ApplicationAction::OpenSelectedFolder,
                ),
            ] {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    actions.push(ApplicationAction::SelectResult(entry.full_path.clone()));
                    actions.push(action);
                    ui.close_menu();
                }
            }
        });
```

with:

```rust
        response.context_menu(|ui| {
            draw_item_actions_menu(ui, entry, state, actions);
        });
```

- [ ] **Step 4: Add the helper directly after `draw_file_name_cell`**

```rust
fn draw_item_actions_menu(
    ui: &mut egui::Ui,
    entry: &Entry,
    state: &ApplicationState,
    actions: &mut Vec<ApplicationAction>,
) {
    let can_act = state.result_selected(entry) && !state.scan_controls_disabled();
    let can_rescan = can_act && state.pending_scan_target.is_none();
    let mut choose = |action: ApplicationAction, ui: &mut egui::Ui| {
        actions.push(action);
        ui.close_menu();
    };

    if ui
        .add_enabled(can_act, egui::Button::new("Open"))
        .on_hover_text(
            "Open with the default app; falls back to Open with… if none is set.",
        )
        .clicked()
    {
        choose(ApplicationAction::OpenSelectedFile, ui);
    }
    if ui
        .add_enabled(can_act, egui::Button::new("Open with…"))
        .clicked()
    {
        choose(ApplicationAction::OpenSelectedWith, ui);
    }
    if ui
        .add_enabled(can_act, egui::Button::new("Open containing folder"))
        .clicked()
    {
        choose(ApplicationAction::OpenSelectedFolder, ui);
    }
    if ui
        .add_enabled(can_rescan, egui::Button::new("Rescan selected folder"))
        .clicked()
    {
        choose(ApplicationAction::RequestFolderRescan, ui);
    }
}
```

- [ ] **Step 5: Check selection and dispatch order**

`App::update` dispatches queued actions in insertion order after drawing. Confirm
that right-click queues selection before the menu can dispatch an action and that
the menu requires `result_selected(entry)`. If selection fails, its actions stay
disabled rather than targeting a previous selection.

- [ ] **Step 6: Verify the patch**

Run: `git --no-pager diff -U0 -- src/ui.rs`
Expected: the old `enabled = !state.is_busy()` loop is gone. `draw_item_actions_menu` is defined once and called once. `draw_folder_tree` and `draw_flat_list` are unchanged; the selection reducer also searches the loaded tree cache.

---

### Task 3: Update the toolbar layout spec

**Files:**
- Modify: `docs/superpowers/specs/2026-12-14-egui-toolbar-layout-design.md:82-92` (section 3, "Results action bar")

**Interfaces:**
- Consumes: none.
- Produces: none.

- [ ] **Step 1: Update section 3 of the toolbar spec**

Replace the **Left** bullet in section 3 with:

```markdown
- **Left:** the `Folder Tree` / `Flat List` view toggle. The item actions
  `Open`, `Open with...`, `Open containing folder`, and `Rescan selected
  folder` moved to the right-click menu on file names in both views.
```

- [ ] **Step 2: Verify**

Run: `git --no-pager diff -- docs/`
Expected: only section 3 of the toolbar spec is modified; the previously
untracked plan is not included in this diff.

---

## Verification

Run on a machine with Rust installed (`cargo` is not available on the planning machine):

1. `cargo fmt --check`. Expected: exit 0, no diff output.
2. `cargo clippy --all-targets -- -D warnings`. Expected: exit 0. Watch for unused variable warnings in `draw_results_toolbar`, and for `state` being unused in `draw_file_name_cell` if the closure no longer needs it.
3. `cargo test`. Expected: all tests pass, including the new tree-selection regression test. The existing action-dispatch reducer arms remain unchanged.

## Manual right-click checklist

Run `cargo run` with an indexed mode, then check each item:

- [ ] The toolbar shows only `Folder Tree` / `Flat List` on the left and `Previous` / page summary / `Next` on the right. There is no separator after the view toggle.
- [ ] In Folder Tree view, right-click an unselected file's name. The menu opens and the file becomes selected before choosing an action. Repeat with a tree file outside the current flat-list page.
- [ ] In Flat List view, right-click an unselected file's name. The menu opens and the file becomes selected before choosing an action.
- [ ] `Open` opens the file in the default app. Double-click still opens it too.
- [ ] `Open with…` opens the chooser.
- [ ] `Open containing folder` opens the parent folder in Explorer.
- [ ] `Rescan selected folder` starts a recursive scan of the clicked row's parent folder. The status shows the folder-rescan scan kind.
- [ ] With no previous selection and no scan running, right-click a file name; after selection, all four items are enabled. Start a scan, then right-click a file name: all four items are disabled. `Rescan selected folder` also stays disabled while a pending scan target exists.
- [ ] Right-clicking a folder row in the tree does not open the file menu. Folder expand, collapse, and filter clicks work as before.
- [ ] Right-click at a narrow window width. The menu stays usable and is not clipped.
