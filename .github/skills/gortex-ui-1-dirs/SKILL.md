---
name: gortex-ui-1-dirs
description: "Work in the ui +1 dirs area — 63 symbols across 5 files (76% cohesion)"
---

# ui +1 dirs

63 symbols | 5 files | 76% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/mod.rs`
- `src/ui/mod.rs`
- `src/ui/results.rs`
- `src/ui/results_style.rs`
- `src/ui/state.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/mod.rs` | Default |
| `src/ui/mod.rs` | entries, SelectResult, total, 0, FolderChildPage |
| `src/ui/results.rs` | draw_tree_node, width, depth, context, columns, ... |
| `src/ui/results_style.rs` | ResultsRowStyle, results_row_style, ui, striped, hovered, ... |
| `src/ui/state.rs` | folder, result_selected, folder_has_more_files, entry |

## Connected Communities

- **ui · wrapped_job** (3 cross-edges)
- **ui +3 dirs** (3 cross-edges)
- **ui +4 dirs** (2 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui · filter_change_expands_ancestors…** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-41")
explore(operation:"context", task:"understand ui +1 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
