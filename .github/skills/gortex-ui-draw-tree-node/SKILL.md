---
name: gortex-ui-draw-tree-node
description: "Work in the ui · draw_tree_node area — 56 symbols across 4 files (78% cohesion)"
---

# ui · draw_tree_node

56 symbols | 4 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/mod.rs`
- `src/ui/results.rs`
- `src/ui/results_style.rs`
- `src/ui/state.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/mod.rs` | 0, SelectResult |
| `src/ui/results.rs` | state, draw_tree_node, context, depth, actions, ... |
| `src/ui/results_style.rs` | draw_styled_cell, row_index, add_contents, striped, selected, ... |
| `src/ui/state.rs` | result_selected, entry, folder, folder_has_more_files |

## Connected Communities

- **ui +3 dirs** (3 cross-edges)
- **ui · wrapped_job** (3 cross-edges)
- **ui +4 dirs** (2 cross-edges)
- **ui · mode_label** (1 cross-edges)
- **ui +1 dirs** (1 cross-edges)
- **ui · filter_change_expands_ancestors…** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-40")
explore(operation:"context", task:"understand ui · draw_tree_node", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
