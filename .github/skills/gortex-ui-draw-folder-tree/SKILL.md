---
name: gortex-ui-draw-folder-tree
description: "Work in the ui · draw_folder_tree area — 38 symbols across 4 files (68% cohesion)"
---

# ui · draw_folder_tree

38 symbols | 4 files | 68% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/mod.rs`
- `src/ui/results.rs`
- `src/ui/results_style.rs`
- `src/ui/state.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/mod.rs` | ResultsView, 0, FolderTree, FlatList |
| `src/ui/results.rs` | state, ui, state, actions, actions, ... |
| `src/ui/results_style.rs` | ResultsColumns, results_table_width, widths, show_folder, widths, ... |
| `src/ui/state.rs` | loaded_folder_entries |

## Connected Communities

- **ui +1 dirs** (6 cross-edges)
- **ui · wrapped_job** (2 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-40")
explore(operation:"context", task:"understand ui · draw_folder_tree", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
