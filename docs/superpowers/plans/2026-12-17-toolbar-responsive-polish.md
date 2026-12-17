# Toolbar Responsive Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On narrow toolbar widths, keep the `Month YYYY - MM` filter group together as one wrapping unit and give the `Scan ▾` button a minimum width.

**Architecture:** Both changes are local layout edits inside two existing egui drawing functions in `src/ui.rs`. No state, action, or scan logic changes. The Month inputs are grouped in a nested `ui.horizontal` sub-row inside the existing `horizontal_wrapped` filter row, so egui wraps the sub-row as a single unit. The Scan button is replaced with an egui `MenuButton` built from a `Button` with `min_size`.

**Tech Stack:** Rust, egui/eframe 0.31.1 (pinned in `Cargo.toml`), Cargo fmt/clippy/test.

## Global Constraints

- egui and eframe are pinned to `=0.31.1` in `Cargo.toml`; do not change versions.
- Only `src/ui.rs` changes in code. The spec file already exists at `docs/superpowers/specs/2026-12-17-toolbar-responsive-polish-design.md`.
- Do not touch `src/scan_menu.rs`, `src/theme.rs`, scan/elevation/indexing/filtering logic, or the file-row context menu.
- Comment code only where it needs clarification (none is needed for these changes).
- Validation commands: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.

---

### Task 0: Verify the local Rust toolchain

**Files:** none changed.

- [ ] **Step 1: Confirm a default toolchain exists**

Run: `cargo --version`
Expected: a version string such as `cargo 1.xx.x`. If the output is the rustup error "no default is configured", run `rustup default stable` and repeat this step.

- [ ] **Step 2: Confirm the project builds before any change**

Run: `cargo build`
Expected: `Finished` with no errors. This is the baseline before editing.

- [ ] **Step 3: Confirm the egui 0.31.1 `MenuButton` API**

Run: `cargo doc -p egui --no-deps --open` is not needed. Instead, grep the fetched sources:
Run: `Get-ChildItem -Path $env:USERPROFILE\.cargo\registry\src -Recurse -Filter menu.rs | Where-Object { $_.FullName -like '*egui-0.31.1*containers*' }`
Expected: a path under `containers\menu.rs`. Open it and confirm these exist:
- `pub struct MenuButton` with `pub fn from_button(button: Button<'_>) -> Self`
- `pub fn ui<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> (Response, InnerResponse<Option<R>>)`
- `Button::min_size(self, min_size: Vec2) -> Self` in `widgets/button.rs`

If `MenuButton::from_button` is missing, use `egui::containers::menu::MenuButton::new(...)` and call `ui.spacing_mut().button_padding` to adjust padding, then note the deviation in the final summary.

---

### Task 1: Keep the Month YYYY - MM group together

**Files:**
- Modify: `src/ui.rs` in `draw_filter_controls` (the block that currently calls `ui.label("Month");` followed by the `YYYY` and `MM` `TextEdit` inputs)

**Interfaces:**
- Consumes: `state.month_year: String`, `state.month_number: String`, `ApplicationAction::SetMonthFilter { year, month }` (existing, unchanged).
- Produces: nothing new for other tasks.

- [ ] **Step 1: Replace the inline Month widgets with a nested sub-row**

Find this block in `draw_filter_controls`:

```rust
        ui.label("Month");
        let year_changed = ui
            .add(
                egui::TextEdit::singleline(&mut year)
                    .desired_width(44.0)
                    .hint_text("YYYY"),
            )
            .changed();
        ui.label("-");
        let month_changed = ui
            .add(
                egui::TextEdit::singleline(&mut month)
                    .desired_width(30.0)
                    .hint_text("MM"),
            )
            .changed();
        if year_changed || month_changed {
```

Replace it with:

```rust
        let (year_changed, month_changed) = ui
            .horizontal(|ui| {
                ui.label("Month");
                let year_changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut year)
                            .desired_width(44.0)
                            .hint_text("YYYY"),
                    )
                    .changed();
                ui.label("-");
                let month_changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut month)
                            .desired_width(30.0)
                            .hint_text("MM"),
                    )
                    .changed();
                (year_changed, month_changed)
            })
            .inner;
        if year_changed || month_changed {
```

The `year` and `month` `String` locals are mutably borrowed inside the closure. That is fine because the closure runs synchronously and the return value is copied out before `actions.push`.

- [ ] **Step 2: Check it compiles**

Run: `cargo build`
Expected: `Finished` with no errors or warnings.

- [ ] **Step 3: Commit**

```bash
git add src/ui.rs
git commit -m "Keep Month YYYY - MM filter group together on narrow widths" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 2: Give the Scan button a minimum width

**Files:**
- Modify: `src/ui.rs` in `draw_scan_group` (the `ui.menu_button("Scan ▾", ...)` call inside `ui.add_enabled_ui`)

**Interfaces:**
- Consumes: `scan_menu::scan_menu_items`, `draw_scan_menu_item`, `scan_menu_action`, `state.scan_controls_disabled()` (all existing, unchanged).
- Produces: nothing new.

- [ ] **Step 1: Replace `ui.menu_button` with a `MenuButton` that has a min size**

Find this block in `draw_scan_group`:

```rust
                ui.menu_button("Scan ▾", |ui| {
                    ui.set_min_width(280.0);
                    for item in &items {
                        if draw_scan_menu_item(ui, item) {
                            actions.push(scan_menu_action(item.action));
                            ui.close_menu();
                        }
                    }
                });
```

Replace it with:

```rust
                let scan_button = egui::Button::new("Scan ▾")
                    .min_size(egui::vec2(SCAN_BUTTON_MIN_WIDTH, ui.spacing().interact_size.y));
                egui::containers::menu::MenuButton::from_button(scan_button).ui(ui, |ui| {
                    ui.set_min_width(280.0);
                    for item in &items {
                        if draw_scan_menu_item(ui, item) {
                            actions.push(scan_menu_action(item.action));
                            ui.close_menu();
                        }
                    }
                });
```

- [ ] **Step 2: Add the constant next to the other layout constants**

In `src/ui.rs`, next to `const SCAN_GROUP_WIDTH: f32 = 320.0;` (line 29), add:

```rust
const SCAN_BUTTON_MIN_WIDTH: f32 = 72.0;
```

- [ ] **Step 3: Check it compiles**

Run: `cargo build`
Expected: `Finished` with no errors. If the `MenuButton::ui` return type differs from the Task 0 check, adjust the call to ignore the returned tuple (the closure and action behavior must stay identical).

- [ ] **Step 4: Commit**

```bash
git add src/ui.rs
git commit -m "Give Scan button a minimum width on narrow toolbars" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
```

---

### Task 3: Verify and confirm scope

**Files:** none changed unless a check fails.

- [ ] **Step 1: Format check**

Run: `cargo fmt --check`
Expected: no output and exit code 0. If it reports diffs in `src/ui.rs`, run `cargo fmt` once, then re-run `cargo fmt --check`.

- [ ] **Step 2: Clippy with warnings as errors**

Run: `cargo clippy --all-targets -- -D warnings`
Expected: `Finished` with no warnings.

- [ ] **Step 3: Full test suite**

Run: `cargo test`
Expected: all tests pass. No new tests are added, because the change is layout-only and has no logic to unit test.

- [ ] **Step 4: Confirm only `src/ui.rs` changed in code**

Run: `git --no-pager diff --stat main...HEAD` (or the base branch in use)
Expected: only `src/ui.rs` in code, plus the spec and plan docs.

- [ ] **Step 5: Optional visual check**

Run the app with `cargo run`, shrink the window until the filter row wraps, and confirm that `Month`, `YYYY`, `-`, and `MM` move together and the `Scan ▾` button has room around its label.

---

## Self-Review

- **Spec coverage:** Change 1 (Month group) is Task 1. Change 2 (Scan button width) is Task 2. Out-of-scope files are listed in Global Constraints and not touched. Verification commands are Task 3.
- **Placeholder scan:** The one uncertain API (egui 0.31.1 `MenuButton::from_button` / `ui` signature) is a concrete verification step in Task 0 Step 3 with a stated fallback. No TBD or vague instructions remain.
- **Type consistency:** `SCAN_BUTTON_MIN_WIDTH: f32` is defined in Task 2 Step 2 and used in Step 1 as `f32`. `year_changed` and `month_changed` are `bool` in both the closure and the outer `if`.
