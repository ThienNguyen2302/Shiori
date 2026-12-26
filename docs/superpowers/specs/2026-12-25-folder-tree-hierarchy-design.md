# Folder Tree Hierarchy and Alignment Design

## Goal and scope

Refine only `Folder Tree` in `src/ui/results.rs` and
`src/ui/tests/results_layout.rs`. Replace synthetic folder-chain compaction
with the real hierarchy represented by `FolderTreeNode.folders` and
`FolderTreeNode.files`. Preserve existing expansion state, actions, IDs,
context menus, tooltips, and two-axis scrolling.

Do not modify `Flat List` rendering or behavior. Do not modify Part 1, Part 2,
dialogs, `theme.rs`, or business logic.

## Alternatives considered

1. **Remove chain compaction and render real segment rows (recommended).**
   Every folder node appears once at its actual depth. Expanding a node reveals
   its child folders and files step by step.
2. **Render true hierarchy but keep breadcrumb text visible in every folder
   row.** This preserves the prior breadcrumb styling but repeats path context
   and adds horizontal width pressure.
3. **Keep compacted chains with indentation.** This would improve alignment
   but would not expose the real child-folder hierarchy.

The recommended direction is alternative 1: hierarchy takes precedence over
repeated visible breadcrumb text.

## Folder hierarchy

- Remove `compact_folder_chain` from Folder Tree rendering.
- A drive root, folder segment, and file is each a separate row.
- Each folder row uses `node.name` as its visible label and `node.path` for
  selection, expansion, and hover behavior.
- Expansion remains controlled by `ApplicationState.folder_is_expanded` and
  `ApplicationAction::ToggleTreeFolder`; the existing state set and reducer
  behavior do not change.
- Use the existing depth-based indentation and paint-only connector guides.
  Depth changes actual row structure; caret and marker positions remain
  unchanged.
- When a folder expands, render `node.folders` at `depth + 1`, followed by
  `node.files` at `depth + 1`, preserving the existing child/render order.

## Labels and breadcrumbs

- Folder labels and file names are left-aligned immediately after the caret or
  file marker, never centered.
- Keep `N matching file(s)` right-aligned in the remaining Name-cell area.
- Truncate visible labels within the allocated Name cell rather than allowing
  text to overlap metadata columns or the count.
- Preserve each folder/file's full actionable path in hover text.
- Format folder hover-path chains with ` > ` separators in plain tooltip text;
  separator color muting is not promised for tooltips because the existing
  egui tooltip API is plain text. The visible folder row itself remains a
  segment-only label.
- Preserve existing full-path action payloads and selection behavior.

## Flat List boundary

`ResultsView::FlatList` rendering remains byte-for-byte unchanged. The visible
layout tests may continue to assert existing Flat List behavior, but no new
Flat List UI styling or hierarchy behavior is introduced.

## Tests

Update only `src/ui/tests/results_layout.rs`. Add or revise headless egui
assertions to verify:

- nested folders render as separate rows when expanded;
- a folder expansion reveals child folders/files at progressively greater
  indentation;
- folder names and file names start immediately after their caret or marker;
- matching-file counts remain aligned to the right side of the Name cell;
- breadcrumb hover text includes the full folder chain and underlying path;
- no text exceeds the Name cell or a neighboring metadata boundary;
- behavior remains stable at 1280, 900, 760, and 440 logical px;
- existing Flat List headers and rendering contracts remain unchanged.

## Verification

On a machine with the Rust/MSVC toolchain, run:

```text
cargo fmt --check
cargo test results_layout
cargo clippy --all-targets -- -D warnings
cargo test
```
