# Prototype Visual Alignment and Scan Control Consolidation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restyle the egui desktop UI to match `shiori_desktop_ui_prototype.html`, and replace the standalone `Rescan` button with a single `Scan ▾` dropdown whose first item is `Rescan current target`.

**Architecture:** A new `src/theme.rs` owns egui `Visuals`, spacing, and two small helpers, and is applied once in `main.rs`. A new `src/scan_menu.rs` is a pure model that returns the ordered `Scan ▾` items (title, hint, enabled, action) without egui. `src/ui.rs` only renders those items and maps each action to the existing `ApplicationAction` variants, so no scan, elevation, or persistence logic changes.

**Tech Stack:** Rust, `eframe`/`egui` 0.31.1, existing `ScanTarget` in `src/scan_target.rs`.

## Global Constraints

- Use `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` as the verification commands.
- Do not stage or commit anything. Leave changes in the working tree until verified.
- Do not add dependencies or bundle fonts.
- Comment code only where a reader needs clarification.
- Keep elevation strictly through the existing Confirm scan modal with one-shot `runas`.
- Keep `Rescan selected folder` in the results action bar.
- Do not change scan, index, reconciliation, folder-tree, or filter behavior.

---

## File Structure

- Create: `src/scan_menu.rs`. Pure menu model: `ScanMenuAction`, `ScanMenuItem`, `scan_menu_items`.
- Create: `src/theme.rs`. `apply`, `card_frame`, `primary_scope`, and palette constants.
- Modify: `src/lib.rs`. Declare `pub mod scan_menu;` and `pub mod theme;`.
- Modify: `src/main.rs`. Call `shiori::theme::apply(&creation_context.egui_ctx)`.
- Modify: `src/ui.rs`. Remove the Rescan button, render `Scan ▾` from the model, wrap the toolbar in `card_frame`, and align `ERROR_COLOR`.
- Modify: `docs/superpowers/specs/2026-12-09-scan-flow-ux-design.md`. Add a revision note.
- Modify: `README.md`. Update the scan description.

---

### Task 1: Scan menu model

**Files:**
- Create: `src/scan_menu.rs`
- Modify: `src/lib.rs` (add `pub mod scan_menu;` between `pub mod repair;` and `pub mod scan_target;`)

**Interfaces:**
- Consumes: `crate::scan_target::ScanTarget` (`All`, `Custom(PathBuf)`).
- Produces:
  - `pub enum ScanMenuAction { RescanCurrentTarget, ScanAllDrives, ChooseFolder }`, deriving `Clone, Copy, Debug, Eq, PartialEq`.
  - `pub struct ScanMenuItem { pub action: ScanMenuAction, pub title: String, pub hint: Option<String>, pub enabled: bool }`, deriving `Clone, Debug, Eq, PartialEq`.
  - `pub fn scan_menu_items(target: &ScanTarget, controls_disabled: bool) -> Vec<ScanMenuItem>`.

- [ ] **Step 1: Write the failing tests**

Create `src/scan_menu.rs` with only the test module first:

```rust
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn actions(items: &[ScanMenuItem]) -> Vec<ScanMenuAction> {
        items.iter().map(|item| item.action).collect()
    }

    #[test]
    fn menu_order_puts_rescan_first_then_all_then_choose() {
        let target = ScanTarget::Custom(PathBuf::from(r"C:\Photos\Summer"));
        let items = scan_menu_items(&target, false);
        assert_eq!(
            actions(&items),
            vec![
                ScanMenuAction::RescanCurrentTarget,
                ScanMenuAction::ScanAllDrives,
                ScanMenuAction::ChooseFolder,
            ]
        );
    }

    #[test]
    fn rescan_is_hidden_while_target_is_all() {
        let items = scan_menu_items(&ScanTarget::All, false);
        assert_eq!(
            actions(&items),
            vec![ScanMenuAction::ScanAllDrives, ScanMenuAction::ChooseFolder]
        );
    }

    #[test]
    fn rescan_for_invalid_custom_target_is_enabled_and_named() {
        let target = ScanTarget::Custom(PathBuf::from(r"..\unsafe"));
        let items = scan_menu_items(&target, false);
        let rescan = &items[0];
        assert_eq!(rescan.action, ScanMenuAction::RescanCurrentTarget);
        assert!(rescan.enabled);
        assert_eq!(rescan.title, r#"Rescan "unsafe""#);
        assert_eq!(rescan.hint.as_deref(), Some(r"..\unsafe"));
    }

    #[test]
    fn every_item_is_disabled_while_scan_controls_are_disabled() {
        let target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));
        assert!(scan_menu_items(&target, true).iter().all(|item| !item.enabled));
        assert!(scan_menu_items(&ScanTarget::All, true).iter().all(|item| !item.enabled));
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test scan_menu`
Expected: FAIL to compile, with `scan_menu_items`, `ScanMenuAction`, `ScanMenuItem`, and `ScanTarget` not found.

- [ ] **Step 3: Write the minimal implementation**

Insert above the test module in `src/scan_menu.rs`:

```rust
use std::path::{Path, PathBuf};

use crate::scan_target::ScanTarget;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanMenuAction {
    RescanCurrentTarget,
    ScanAllDrives,
    ChooseFolder,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanMenuItem {
    pub action: ScanMenuAction,
    pub title: String,
    pub hint: Option<String>,
    pub enabled: bool,
}

pub fn scan_menu_items(target: &ScanTarget, controls_disabled: bool) -> Vec<ScanMenuItem> {
    let enabled = !controls_disabled;
    let mut items = Vec::with_capacity(3);
    if let ScanTarget::Custom(path) = target {
        items.push(ScanMenuItem {
            action: ScanMenuAction::RescanCurrentTarget,
            title: format!("Rescan \"{}\"", target_name(path)),
            hint: Some(path.display().to_string()),
            enabled,
        });
    }
    items.push(ScanMenuItem {
        action: ScanMenuAction::ScanAllDrives,
        title: "All available drives".to_owned(),
        hint: None,
        enabled,
    });
    items.push(ScanMenuItem {
        action: ScanMenuAction::ChooseFolder,
        title: "Choose a folder/drive…".to_owned(),
        hint: None,
        enabled,
    });
    items
}

/// Display-only name. Path identity still uses the full `PathBuf`.
fn target_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test scan_menu`
Expected: PASS, 4 tests.

---

### Task 2: Theme module and app wiring

**Files:**
- Create: `src/theme.rs`
- Modify: `src/lib.rs` (add `pub mod theme;` between `pub mod scan_target;` and `pub mod ui;`, after `pub mod scanner;`)
- Modify: `src/main.rs:46-48`

**Interfaces:**
- Consumes: `egui` 0.31.1.
- Produces:
  - `pub fn apply(ctx: &egui::Context)`.
  - `pub fn card_frame() -> egui::Frame`.
  - `pub fn primary_scope<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R`.
  - `pub const ACCENT: egui::Color32`, `pub const ERROR: egui::Color32`.

Theme code has no unit tests. It only holds styling constants and helpers, and the spec excludes constant-only tests. It is verified by compiling, plus the manual visual check in Task 4.

- [ ] **Step 1: Create `src/theme.rs`**

```rust
use egui::{Color32, CornerRadius, Margin, Stroke};

const PANEL: Color32 = Color32::from_rgb(0xee, 0xf1, 0xf5);
const SURFACE: Color32 = Color32::from_rgb(0xf8, 0xfa, 0xfc);
const WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
const BORDER: Color32 = Color32::from_rgb(0xe2, 0xe8, 0xf0);
const TEXT: Color32 = Color32::from_rgb(0x0f, 0x17, 0x2a);
const HOVER_FILL: Color32 = Color32::from_rgb(0xf1, 0xf5, 0xf9);
const SELECTION: Color32 = Color32::from_rgb(0xe0, 0xf2, 0xfe);
pub const ACCENT: Color32 = Color32::from_rgb(0x02, 0x84, 0xc7);
const ACCENT_HOVER: Color32 = Color32::from_rgb(0x03, 0x69, 0xa1);
pub const ERROR: Color32 = Color32::from_rgb(0xb9, 0x1c, 0x1c);

const CONTROL_ROUNDING: CornerRadius = CornerRadius::same(8);
const PANEL_ROUNDING: CornerRadius = CornerRadius::same(12);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = PANEL;
    visuals.window_fill = WHITE;
    visuals.extreme_bg_color = WHITE;
    visuals.faint_bg_color = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = PANEL_ROUNDING;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = SELECTION;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);

    let widgets = &mut visuals.widgets;
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = CONTROL_ROUNDING;
        widget.bg_stroke = Stroke::new(1.0, BORDER);
    }
    widgets.hovered.weak_bg_fill = HOVER_FILL;
    widgets.hovered.bg_fill = HOVER_FILL;

    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
    });
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(PANEL_ROUNDING)
        .inner_margin(Margin::same(12))
}

/// Accent-fills the controls added inside `add_contents`. The change is scoped to a child `Ui`, so it does not leak to other buttons.
pub fn primary_scope<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        let widgets = &mut ui.style_mut().visuals.widgets;
        for visuals in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
            visuals.weak_bg_fill = ACCENT;
            visuals.bg_fill = ACCENT;
            visuals.fg_stroke.color = WHITE;
            visuals.bg_stroke = Stroke::new(1.0, ACCENT);
        }
        widgets.hovered.weak_bg_fill = ACCENT_HOVER;
        widgets.hovered.bg_fill = ACCENT_HOVER;
        add_contents(ui)
    })
    .inner
}
```

Note: `egui` 0.31 renamed `Rounding` to `CornerRadius` and `rounding` to `corner_radius`, and `Frame::none()` to `Frame::new()`. If the compiler reports otherwise, follow the compiler's suggested names.

- [ ] **Step 2: Declare the module and wire it into the app**

In `src/lib.rs`, add `pub mod theme;` after `pub mod scanner;`.

In `src/main.rs`, replace the creation closure:

```rust
        Box::new(move |creation_context| {
            shiori::theme::apply(&creation_context.egui_ctx);
            Ok(Box::new(shiori::ui::App::new(startup, admin_status)))
        }),
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo build`
Expected: PASS with no errors. Fix any egui 0.31 naming mismatches reported by the compiler.

- [ ] **Step 4: Commit**

Not applicable. Do not stage or commit.

---

### Task 3: Scan toolbar consolidation in ui.rs

**Files:**
- Modify: `src/ui.rs` near `draw_scan_filter_bar` (around lines 2182–2220). The `ui.separator();` that precedes the scan `ui.horizontal` block is kept.
- Modify: `src/ui.rs` `ERROR_COLOR` at line 25.
- Modify: `src/ui.rs` imports to add `use crate::scan_menu::{self, ScanMenuAction, ScanMenuItem};` and `use crate::theme;`.
- Modify: the call site of `draw_scan_filter_bar(` to wrap it in `theme::card_frame()`. Locate it with grep.

**Interfaces:**
- Consumes: `scan_menu::scan_menu_items(&ScanTarget, bool) -> Vec<ScanMenuItem>`, `theme::primary_scope`, `theme::card_frame`, `theme::ERROR`, and the existing `ApplicationAction::{RequestFullRescan, ChooseAll, RequestCustomPicker}`.
- Produces: `fn scan_menu_action(action: ScanMenuAction) -> ApplicationAction`.

- [ ] **Step 1: Check current coverage**

Run grep for `scan request is invalid` and `Rescan` in `src/ui.rs`. Confirm the invalid custom target path already reports an error without scanning (`request_full_scan` at `src/ui.rs` around line 585). Existing tests call `state.reduce(ApplicationAction::RequestFullRescan)` directly and do not depend on the button, so they need no change.

- [ ] **Step 2: Write the failing test**

Add to the existing `#[cfg(test)]` module in `src/ui.rs`, next to the existing tests that reduce `RequestFullRescan`. First find an existing test that builds an invalid custom target state and reuses its setup helper. Then add:

```rust
    #[test]
    fn rescan_for_invalid_custom_target_reports_error_and_starts_no_scan() {
        let mut state = test_state_with_custom_target(PathBuf::from(r"..\unsafe"));
        state.reduce(ApplicationAction::RequestFullRescan);
        assert!(state.active_job.is_none());
        assert_eq!(state.scan_target, ScanTarget::Custom(PathBuf::from(r"..\unsafe")));
        assert!(state.status.contains("scan request is invalid"));
    }
```

Replace `test_state_with_custom_target` with the actual helper name the existing tests use. Also replace `state.status` with the actual status field name used by the existing tests. Both come from the surrounding test code.

- [ ] **Step 3: Run the test to verify it fails or is confirmed**

Run: `cargo test rescan_for_invalid_custom_target_reports_error_and_starts_no_scan`
Expected: PASS if the existing behavior already matches. Treat it as a guard against regression, since the spec requires this behavior. If it FAILS, stop and report the failure rather than changing scan behavior.

- [ ] **Step 4: Replace the standalone Rescan button with the Scan ▾ menu**

In `draw_scan_filter_bar`, replace the whole `ui.horizontal(|ui| { ... })` block that starts with `let target_controls_enabled` and ends after the Rescan `.clicked()` block with:

```rust
        ui.horizontal(|ui| {
            let items = scan_menu::scan_menu_items(
                &state.scan_target,
                state.scan_controls_disabled(),
            );
            theme::primary_scope(ui, |ui| {
                ui.menu_button("Scan ▾", |ui| {
                    for item in &items {
                        if draw_scan_menu_item(ui, item) {
                            actions.push(scan_menu_action(item.action));
                            ui.close_menu();
                        }
                    }
                });
            });

            let target_label = match &state.scan_target {
                ScanTarget::All => "All available drives".to_owned(),
                ScanTarget::Custom(path) => path.display().to_string(),
            };
            ui.add_sized(
                [150.0, ui.spacing().interact_size.y],
                egui::Label::new(target_label.clone()).truncate(),
            )
            .on_hover_text(target_label);
        });
```

Add these helpers next to `draw_scan_filter_bar`:

```rust
fn draw_scan_menu_item(ui: &mut egui::Ui, item: &ScanMenuItem) -> bool {
    let text = match &item.hint {
        Some(hint) => format!("{}\n{hint}", item.title),
        None => item.title.clone(),
    };
    let response = ui.add_enabled(item.enabled, egui::Button::new(text));
    if let Some(hint) = &item.hint {
        response.clone().on_hover_text(hint);
    }
    response.clicked()
}

fn scan_menu_action(action: ScanMenuAction) -> ApplicationAction {
    match action {
        ScanMenuAction::RescanCurrentTarget => ApplicationAction::RequestFullRescan,
        ScanMenuAction::ScanAllDrives => ApplicationAction::ChooseAll,
        ScanMenuAction::ChooseFolder => ApplicationAction::RequestCustomPicker,
    }
}
```

Wrap the existing `draw_scan_filter_bar(ui, ...)` call site in `theme::card_frame().show(ui, |ui| { ... });`. Only change the framing, not its arguments.

- [ ] **Step 5: Align the error color**

Replace the `ERROR_COLOR` constant at line 25 with:

```rust
const ERROR_COLOR: egui::Color32 = theme::ERROR;
```

- [ ] **Step 6: Verify**

Run: `cargo test ui`
Expected: PASS, including the new test. Then run `cargo build`. Expected: PASS.

- [ ] **Step 7: Commit**

Not applicable. Do not stage or commit.

---

### Task 4: Documentation and full verification

**Files:**
- Modify: `docs/superpowers/specs/2026-12-09-scan-flow-ux-design.md`. Add a revision note near the top.
- Modify: `README.md`. Find the scan description with grep for `Rescan` and `Scan`.

- [ ] **Step 1: Add the scan-flow revision note**

Insert after the document's status or title block:

```markdown
> **Revision (2026-12-14):** The scan toolbar now has a single `Scan ▾` dropdown. Its first item is `Rescan current target` (shown only for a custom target), followed by `All available drives` and `Choose a folder/drive…`. The standalone Rescan button and the statement that Rescan stays "immediately available" next to Scan are superseded. See [Prototype Visual Alignment](./2026-12-14-prototype-visual-alignment-design.md).
```

- [ ] **Step 2: Update the README**

Replace each description of a standalone Rescan button with one sentence: "Use **Scan ▾** to rescan the current target, scan all available drives, or choose a folder/drive."

- [ ] **Step 3: Run the full checks**

Run each command and confirm it passes:
- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`

If `cargo fmt --check` fails, run `cargo fmt` and then re-run the check.

- [ ] **Step 4: Manual visual check**

Run `cargo run`. Compare the UI side by side with `shiori_desktop_ui_prototype.html`. Check at a normal width and a narrow width:
- The Scan ▾ menu shows items in order, with Rescan first only when a custom target is set.
- No standalone Rescan button appears.
- The invalid custom target path reports an error and does not start a scan.
- Confirm scan still appears before any elevated start.

- [ ] **Step 5: Clean up**

Remove any temporary files. Do not stage or commit.

---

## Self-Review Notes

- **Spec coverage:** theme `apply` (Task 2), `card_frame` and primary styling (Task 2, Task 3), Rescan removal and menu order (Task 3), hidden-while-All and enabled-invalid rules (Task 1, Task 3 guard test), elevation unchanged (no change made), docs (Task 4), manual check (Task 4).
- **Deliberate deviations from the spec:**
  - `scan_menu_items` takes `(target, controls_disabled)` only. The spec's `available_drives` parameter is unused, since Rescan is hidden for All and the other items depend only on the disabled state. This avoids a dead parameter.
  - The spec's test `rescan_is_disabled_when_all_has_no_drives` conflicts with its own rule "hidden while the target is All". The user's explicit choice is to hide Rescan while All, so that test is replaced by `every_item_is_disabled_while_scan_controls_are_disabled`.
  - `ScanMenuAction` is a new pure enum, because `ui.rs`'s `ApplicationAction` is private. `ui.rs` maps the actions through `scan_menu_action`.
  - The spec's `primary_button(text)` helper is `theme::primary_scope(ui, ...)`, because `menu_button` cannot take a styled `Button`.
- **Type consistency:** `ScanMenuAction` variants, `ScanMenuItem` fields, and `scan_menu_items(&ScanTarget, bool)` match across Tasks 1 and 3. `theme::primary_scope`, `theme::card_frame`, and `theme::ERROR` match across Tasks 2 and 3.
