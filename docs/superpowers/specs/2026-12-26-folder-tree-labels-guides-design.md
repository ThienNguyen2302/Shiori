# Folder Tree File Alignment and Guide Refinement

## Scope

Refine Folder Tree in `src/ui/results.rs` and
`src/ui/tests/results_layout.rs`. The user approved one narrow exception:
remove only the obsolete tree-guide helper from `src/ui/results_style.rs`
to avoid dead-code warnings. Keep Flat List rendering and behavior,
Part 1/2, all shared style tokens, `theme.rs`, dialogs, business logic,
IDs, actions, tooltips, and two-axis scrolling unchanged.

## Evidence and alternatives

The file-name cell currently gives a default-centered button the full
remaining Name-cell width. Folder labels already use a left-aligned layout.
The existing file alignment assertion only checks that text appears after
the marker, which also permits centered text.

1. **Recommended and approved:** explicitly left-align the existing
   full-width button in Folder Tree; strengthen guides and increase
   indentation locally.
2. Use a content-width button. This reduces implementation effort but changes
   the clickable area.
3. Track last siblings and ancestor continuation to paint accurate `├`/`└`
   branches. This adds traversal state and is deferred.

## File-name alignment

- In the shared file-name renderer, apply explicit left text alignment only
  for tree rows. Preserve Flat List's current rendering path.
- Keep the button's allocated width and height, interactions, context menu,
  and full-path tooltip unchanged.
- Position short names immediately after the blue dot, allowing only the
  existing marker spacing and normal button padding. Do not insert
  width-dependent space before the text.
- Retain truncation within the Name cell for long names.

## Indentation and guides

- Use a tree-local 20 logical px indentation step, increased from 16 px.
  Do not change the shared constant or shared style module.
- Keep the existing 126 px indentation cap. Folder rows, file rows,
  load-more rows, and connector geometry use consistent effective offsets.
- Paint tree-local vertical and horizontal guides using a solid slate
  `RGB(148, 163, 184)` stroke, one logical px wide, aligned to the physical
  pixel grid.
- Clip guides to the Name cell. Horizontal ticks stop before the caret or
  file marker and do not overlap labels.
- Preserve existing guide topology; guides remain paint-only and create
  no widgets or hit targets.
- Keep folder counts right-aligned and all metadata columns unchanged.

## Tests

Update the existing headless layout tests rather than adding tooling.
Exercise 1280, 900, 760, and 440 logical px.

- Render short file names `README.md`, `SKILL.md`, and `url-reference.md`.
  Measure the text's actual starting x coordinate against its row's dot;
  bound the gap to marker spacing and button padding so the current
  centered implementation fails.
- Verify sibling labels share a starting x coordinate, while child rows
  advance by the indentation step before the existing cap.
- Verify vertical and horizontal guides are painted with the intended
  contrast on white and zebra rows and end before markers.
- Retain long-name truncation, right-edge clipping, folder-count alignment,
  hierarchy expansion, tooltip, and existing Flat List regression checks.

## Verification

Run the focused layout tests first. On a machine with Rust and the MSVC
toolchain, run:

```text
cargo fmt --check
cargo test results_layout
cargo clippy --all-targets -- -D warnings
cargo test
```

The prior session reported that MSVC `link.exe` was unavailable. Report any
current verification limitation explicitly; do not treat source inspection
or formatting as evidence that layout tests pass.
