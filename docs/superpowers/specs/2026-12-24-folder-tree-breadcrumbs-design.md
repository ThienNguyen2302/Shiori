# Folder Tree Breadcrumb Labels Design

## Goal and scope

Render compacted Folder Tree folder chains as readable breadcrumbs, such as
`folder > subfolder > leaf`, without changing the underlying paths, filtering,
or folder actions. Keep the change limited to `src/ui/results.rs` and
`src/ui/tests/results_layout.rs`; do not modify Part 1, Part 2, `theme.rs`,
dialogs, business logic, widget or scroll-area IDs, or two-axis scrolling.

## Rendering

- Keep the compacted chain in the existing bounded Name-cell button.
- Build its text as one egui `LayoutJob`, styling folder-name sections with the
  existing strong text style and ` > ` separator sections with the existing
  muted result color. The button remains width-constrained and truncates within
  the Name cell.
- Left-align the breadcrumb after the existing caret and indentation.
- Right-align the `N matching file(s)` summary in the remaining Name-cell space.
- Use the full `node.path` as the folder-row hover text. Keep folder selection,
  expansion, and all emitted actions based on the unchanged `PathBuf`.
- Leave connector guides paint-only and preserve their positions and all
  existing hit targets.

## Tests

Extend `src/ui/tests/results_layout.rs` with headless egui assertions at 1280,
900, 760, and 440 logical px. Verify that:

- compacted folder text uses ` > ` separators and the separator text is muted;
- breadcrumb text begins at the left edge of its allocated label area after the
  caret/indent, and the matching-file summary is aligned to the Name-cell right
  edge without crossing into another column;
- long breadcrumbs remain clipped to the Name cell;
- hovering the folder label exposes the full underlying path.

Retain existing coverage for responsive headers, row alignment, clipping,
actions, selection, and scrolling. Do not change unrelated tests or add test
dependencies.

## Verification

Run `cargo fmt --check`, the focused `cargo test results_layout`, then
`cargo clippy --all-targets -- -D warnings` and `cargo test` when the Rust/MSVC
toolchain is available. The broader Part 3 invariants remain covered by the
existing layout test suite.
