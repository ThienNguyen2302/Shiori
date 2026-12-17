# Header Visual Alignment Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Match the prototype's top header without changing application behavior.

**Architecture:** Keep header drawing in `src/ui/dialogs.rs`, using the existing state and `ApplicationAction::SwitchMode`. Configure only the top panel in `src/ui/mod.rs`; do not change global theme or other panels. Exercise the header using an egui context and verify the actual appearance on Windows.

**Tech Stack:** Rust, egui/eframe 0.31.1, Cargo.

## Global Constraints

- Reference: `shiori_desktop_ui_prototype.html`; design: `docs\superpowers\specs\2026-12-17-header-visual-alignment-design.md`.
- Do not run Cargo on the current machine.
- Keep mode, scan, target, elevation, filtering, action handling, and `crate::` and public module paths unchanged.
- Do not alter the filter bar, scan controls, results toolbar, results views, `ScrollArea` IDs or bounds, dialogs, bottom status bar, or global theme.
- Do not modify the prototype or its existing uncommitted changes.
- Keep original paths in state; truncation is display-only, with the full target in the hover tooltip.
- Preserve pointer and keyboard mode-switch behavior, disabled controls, and the unknown-privilege error tooltip.
- Use no new dependency or font; follow the repository's file-length rules.

---

### Task 1: Implement and verify the header

**Files:**
- Modify: `src\ui\dialogs.rs`, `draw_top_bar` and `draw_admin_status`.
- Modify: `src\ui\mod.rs`, top-panel frame only.
- Modify: `src\ui\tests\mod.rs`, add `mod header;`.
- Create: `src\ui\tests\header.rs`, headless header tests.

**Interfaces:**
- Consumes: `draw_top_bar(ui: &mut egui::Ui, state: &ApplicationState, show_modes: bool, actions: &mut Vec<ApplicationAction>)`, `state.scan_target`, `state.admin_status`, `state.scan_controls_disabled()`, and `mode_label`.
- Produces: the same `SwitchMode` actions and a read-only target indicator. No new public interfaces.

- [ ] **Step 1: Add failing header tests**

Add `mod header;` at the end of `src\ui\tests\mod.rs`. Create `src\ui\tests\header.rs`:

```rust
use super::*;

fn render(
    context: &egui::Context,
    state: &ApplicationState,
    started: bool,
    width: f32,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Vec<ApplicationAction>) {
    let mut actions = Vec::new();
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 300.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::super::draw_top_bar(ui, state, started, &mut actions);
            });
        },
    );
    (output, actions)
}

fn text_position(output: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
    output.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape.pos),
        _ => None,
    })
}

#[test]
fn header_shows_target_and_hides_caption_at_narrow_width() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let state = initialized_state(Mode::Media);

    let (wide, _) = render(&context, &state, true, 1280.0, vec![]);
    assert!(text_position(&wide, "Active scan target:").is_some());
    assert!(text_position(&wide, "All available drives").is_some());
    assert!(wide.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        egui::Shape::Rect(rect) if rect.fill == crate::theme::ACCENT
    )));
    let wide_title = text_position(&wide, "Shiori").unwrap();
    let wide_target = text_position(&wide, "All available drives").unwrap();
    assert!((wide_title.y - wide_target.y).abs() < 12.0);

    let (narrow, _) = render(&context, &state, true, 440.0, vec![]);
    assert!(text_position(&narrow, "Active scan target:").is_none());
    assert!(text_position(&narrow, "All available drives").is_some());
    let narrow_title = text_position(&narrow, "Shiori").unwrap();
    let narrow_target = text_position(&narrow, "All available drives").unwrap();
    assert!(narrow_target.y > narrow_title.y + 12.0);

    let (failed, _) = render(&context, &state, false, 1280.0, vec![]);
    assert!(text_position(&failed, "Active scan target:").is_none());
    assert!(text_position(&failed, "All available drives").is_none());
}

#[test]
fn header_shortens_long_unicode_target_without_changing_state() {
    let context = egui::Context::default();
    crate::theme::apply(&context);
    let mut state = initialized_state(Mode::Media);
    let path = PathBuf::from(format!("C:\\{}\\終端.jpg", "長".repeat(40)));
    state.scan_target = ScanTarget::Custom(path.clone());
    let shortened = format!("C:\\{}…{}\\終端.jpg", "長".repeat(13), "長".repeat(9));

    let (output, _) = render(&context, &state, true, 1280.0, vec![]);
    assert!(text_position(&output, &shortened).is_some());
    assert_eq!(state.scan_target, ScanTarget::Custom(path));
}

#[test]
fn header_mode_click_dispatches_only_when_enabled() {
    for disabled in [false, true] {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut state = initialized_state(Mode::Media);
        state.scan_start_pending = disabled;
        let (output, _) = render(&context, &state, true, 1280.0, vec![]);
        let docs = text_position(&output, "Docs").expect("Docs is visible")
            + egui::vec2(4.0, 4.0);
        let _ = render(
            &context,
            &state,
            true,
            1280.0,
            vec![egui::Event::PointerMoved(docs)],
        );
        let pointer = |pressed| egui::Event::PointerButton {
            pos: docs,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = render(&context, &state, true, 1280.0, vec![pointer(true)]);
        let (_, actions) = render(&context, &state, true, 1280.0, vec![pointer(false)]);
        if disabled {
            assert!(actions.is_empty());
        } else {
            assert!(matches!(
                actions.as_slice(),
                [ApplicationAction::SwitchMode(Mode::Docs)]
            ));
        }
    }
}
```

- [ ] **Step 2: Observe the intended failure on the Rust-equipped machine**

```powershell
cargo test ui::tests::header
```

Expected: the target tests fail because the existing header has no target; the mode-click test checks the existing behavior. Do not proceed if the failure is a compilation or harness error.

- [ ] **Step 3: Replace the header and privilege drawing**

In the import at the top of `src\ui\dialogs.rs`, add `ScanTarget`. Replace `draw_top_bar` with the following and add the two helper functions immediately after it:

```rust
pub(super) fn draw_top_bar(
    ui: &mut egui::Ui,
    state: &ApplicationState,
    show_modes: bool,
    actions: &mut Vec<ApplicationAction>,
) {
    let wide = ui.input(|input| input.screen_rect.width() >= 640.0);
    let target = match &state.scan_target {
        ScanTarget::All => "All available drives".to_owned(),
        ScanTarget::Custom(path) => path.display().to_string(),
    };
    let shortened = shorten_header_target(&target);
    let chip_width = (ui
        .painter()
        .layout_no_wrap(
            shortened.clone(),
            egui::FontId::monospace(11.0),
            egui::Color32::WHITE,
        )
        .size()
        .x
        + 18.0)
        .min(260.0);
    let caption_width = if wide {
        ui.painter()
            .layout_no_wrap(
                "Active scan target:".to_owned(),
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            )
            .size()
            .x
            + 8.0
    } else {
        0.0
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 8.0);
        ui.horizontal(|ui| {
            draw_header_icon(ui);
            ui.label(egui::RichText::new("Shiori").size(16.0).strong());
            if show_modes {
                ui.separator();
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(241, 245, 249))
                    .stroke(egui::Stroke::new(
                        1.0,
                        egui::Color32::from_rgb(226, 232, 240),
                    ))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.spacing_mut().button_padding = egui::vec2(12.0, 4.0);
                            ui.style_mut().text_styles.insert(
                                egui::TextStyle::Button,
                                egui::FontId::proportional(12.0),
                            );
                            ui.visuals_mut().selection.bg_fill = crate::theme::ACCENT;
                            ui.visuals_mut().selection.stroke =
                                egui::Stroke::new(1.0, egui::Color32::WHITE);
                            for mode in [Mode::Media, Mode::Docs] {
                                if ui
                                    .add_enabled_ui(!state.scan_controls_disabled(), |ui| {
                                        ui.selectable_label(
                                            state.active_mode == mode,
                                            mode_label(mode),
                                        )
                                    })
                                    .inner
                                    .clicked()
                                {
                                    actions.push(ApplicationAction::SwitchMode(mode));
                                }
                            }
                        });
                    });
            }
            draw_admin_status(ui, &state.admin_status);
        });

        if show_modes {
            let group_width = chip_width + caption_width;
            let remaining = ui.available_width();
            if remaining > group_width + ui.spacing().item_spacing.x {
                ui.add_space(remaining - group_width - ui.spacing().item_spacing.x);
            }
            ui.allocate_ui_with_layout(
                egui::vec2(group_width, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if wide {
                        ui.label(
                            egui::RichText::new("Active scan target:")
                                .size(11.0)
                                .color(egui::Color32::from_rgb(148, 163, 184)),
                        );
                    }
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgb(241, 245, 249))
                        .stroke(egui::Stroke::new(
                            1.0,
                            egui::Color32::from_rgb(226, 232, 240),
                        ))
                        .corner_radius(egui::CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.add_sized(
                                [chip_width - 18.0, 18.0],
                                egui::Label::new(
                                    egui::RichText::new(&shortened)
                                        .monospace()
                                        .size(11.0)
                                        .color(egui::Color32::from_rgb(51, 65, 85)),
                                )
                                .truncate(),
                            );
                        })
                        .response
                        .on_hover_text(&target);
                },
            );
        }
    });
}

fn shorten_header_target(target: &str) -> String {
    let count = target.chars().count();
    if count <= 34 {
        return target.to_owned();
    }
    let start: String = target.chars().take(16).collect();
    let end: String = target.chars().skip(count - 16).collect();
    format!("{start}…{end}")
}

fn draw_header_icon(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 8.0, egui::Color32::from_rgb(15, 23, 42));
    let p = rect.min + egui::vec2(6.0, 6.0);
    let stroke = egui::Stroke::new(1.4, egui::Color32::WHITE);
    ui.painter().line_segment([p + egui::vec2(3.0, 2.0), p + egui::vec2(14.0, 2.0)], stroke);
    ui.painter().line_segment([p + egui::vec2(14.0, 2.0), p + egui::vec2(14.0, 15.0)], stroke);
    ui.painter().line_segment([p + egui::vec2(3.0, 2.0), p + egui::vec2(3.0, 14.0)], stroke);
    ui.painter().line_segment([p + egui::vec2(3.0, 11.0), p + egui::vec2(14.0, 11.0)], stroke);
    ui.painter().line_segment([p + egui::vec2(3.0, 14.0), p + egui::vec2(14.0, 15.0)], stroke);
}
```

Replace only `draw_admin_status` with:

```rust
fn draw_admin_status(ui: &mut egui::Ui, status: &AdminStatus) {
    let (fill, border, text, dot) = match status {
        AdminStatus::Elevated => (
            egui::Color32::from_rgb(236, 253, 245),
            egui::Color32::from_rgb(167, 243, 208),
            egui::Color32::from_rgb(4, 120, 87),
            egui::Color32::from_rgb(16, 185, 129),
        ),
        AdminStatus::Standard => (
            egui::Color32::from_rgb(241, 245, 249),
            egui::Color32::from_rgb(226, 232, 240),
            egui::Color32::from_rgb(71, 85, 105),
            egui::Color32::from_rgb(148, 163, 184),
        ),
        AdminStatus::Unknown(_) => (
            egui::Color32::from_rgb(254, 242, 242),
            egui::Color32::from_rgb(254, 202, 202),
            ERROR_COLOR,
            ERROR_COLOR,
        ),
    };
    let response = egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(egui::CornerRadius::same(20))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, dot);
                ui.label(egui::RichText::new(status.label()).size(12.0).color(text));
            });
        })
        .response;
    if let AdminStatus::Unknown(message) = status {
        response.on_hover_text(message.as_str());
    }
}
```

- [ ] **Step 4: Set the top panel's background and padding**

Replace only the existing `TopBottomPanel::top("shiori_top_bar")` block in `src\ui\mod.rs`:

```rust
        egui::TopBottomPanel::top("shiori_top_bar")
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(context, |ui| {
                draw_top_bar(ui, &self.state, started, &mut actions);
                let rect = ui.min_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left() - 16.0, rect.bottom() + 9.0),
                        egui::pos2(rect.right() + 16.0, rect.bottom() + 9.0),
                    ],
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(226, 232, 240)),
                );
            });
```

- [ ] **Step 5: Run the focused tests**

```powershell
cargo test ui::tests::header
```

Expected: all three header tests pass. If any fails, correct the implementation or test harness and rerun; do not weaken the behavioral assertions. Add a focused test for any non-trivial layout or interaction bug found.

- [ ] **Step 6: Check formatting, lint, and full tests**

```powershell
cargo fmt
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Expected: all checks pass. The new `header.rs` is a normal Rust module, not an `include!` fragment. If any existing `include!` fragment is changed, also run `rustfmt --check` against that fragment.

- [ ] **Step 7: Check the real UI**

On Windows, run `cargo run` and compare against the prototype at 1280 px and at 440 px. Check the icon, title, mode selection, badge colors, border, spacing, right-aligned target, wrapped target, and hidden narrow caption. Check a long Unicode custom target and its full tooltip; first-run setup and startup failure; elevated, standard, and unknown privilege states; mode switching by pointer and keyboard; and disabled switching while scanning. Confirm the existing scan toolbar, bottom status bar, results, and dialogs remain unchanged. Fix and rerun Steps 5–7 if any check fails.

- [ ] **Step 8: Inspect the scoped diff**

```powershell
git --no-pager diff --check
git --no-pager diff -- src\ui\dialogs.rs src\ui\mod.rs src\ui\tests\mod.rs
git status --short
```

Expected: only the specified header files and new header test are part of the implementation; the pre-existing prototype change remains untouched. Do not stage or commit that prototype change.
