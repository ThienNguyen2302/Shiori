# Header Visual Alignment Design

## Goal and scope

Align only the top header with
[`shiori_desktop_ui_prototype.html`](../../../shiori_desktop_ui_prototype.html):
the Shiori icon and title, Media/Docs switcher, privilege badge, and active
scan-target indicator. Keep the existing egui application and its behavior.

The current header uses a plain heading, selectable mode labels, and unframed
privilege text. The target is shown in the scan toolbar but not in the header.
The prototype instead uses a white bordered header, a book icon, a segmented
mode switch, a pill badge, and a right-aligned target chip.

## Header design

- Use a white background, a subtle slate bottom border, approximately 16 px
  horizontal and 10 px vertical padding, and 12 px spacing between groups.
- Place a white book outline in a 28 px dark-slate rounded square, followed by
  the semibold Shiori title. Draw the icon with egui; add no font or dependency.
- Separate the title from a light-slate, rounded, bordered mode-switch group.
  The selected mode has a sky-blue background and white text; the other mode
  uses slate text. Keep the existing mode labels, disabled state, and
  `ApplicationAction::SwitchMode` dispatch.
- Render the existing privilege label as a rounded pill with a status dot.
  Elevated uses the prototype's emerald colors; standard uses slate. Unknown
  remains visibly an error and retains its detection-error tooltip.
- Show the current `state.scan_target` in a slate, bordered, monospace chip
  at the right. Use `All available drives` for All and the displayed path for
  Custom. Preserve the full text in a hover tooltip. Like the prototype,
  shorten long text in the middle to approximately 34 characters and limit
  the chip to 260 px, truncating further if space requires. This is display
  only: never replace or alter the underlying path.
- Hide the target indicator when startup failed.
  During first-run setup it reflects the existing state, not draft drive
  selections; showing it does not persist a target or start a scan.
- At wide widths keep the left group and target group on one row with space
  between them. Allow groups to wrap when they do not fit. Hide the
  `Active scan target:` caption below 640 logical px, as in the prototype;
  retain the chip and tooltip. Keep controls usable at narrow widths.

The existing toolbar target remains in place. The bottom status bar is not
part of this change.

## Boundaries

Change `draw_top_bar` and `draw_admin_status` in `src/ui/dialogs.rs`. Adjust
the top panel in `src/ui/mod.rs` only if needed for the header frame and
padding. Keep styling local to the header; do not change global theme tokens.
Keep the files within the repository's file-length rules.

Do not change scan, elevation, filtering, mode, or target state; action
handling; `crate::` or public module paths; filter and scan controls; results
toolbars and views; `ScrollArea` IDs or bounds; or dialogs. Preserve keyboard
and pointer interaction for the mode switch and the existing unknown-status
tooltip.

## Verification

On a machine with Rust installed, run:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

If an `include!` test fragment is touched, also run `rustfmt --check` on that
fragment. Visually compare the header with the prototype at normal and narrow
widths. Check both modes, disabled mode controls during a scan, administrator,
standard and unknown privilege states, All and long custom targets, tooltip
text, first-run setup, and startup failure. Confirm wrapping does not obscure
or overlap controls and that the toolbar and bottom status bar remain unchanged.

Implementation and Rust verification are paused until Rust is available.
