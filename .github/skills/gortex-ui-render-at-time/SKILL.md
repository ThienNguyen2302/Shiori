---
name: gortex-ui-render-at-time
description: "Work in the ui · render_at_time area — 33 symbols across 4 files (71% cohesion)"
---

# ui · render_at_time

33 symbols | 4 files | 71% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/tests/path_tooltip.rs`
- `src/ui/tests/results_layout.rs`
- `src/ui/tests/tree_workers.rs`
- `src/ui/theme.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/tests/path_tooltip.rs` | truncated_folder_cell_has_only_one_full_path_tooltip, assert_tooltip_bounds, text, view, target, ... |
| `src/ui/tests/results_layout.rs` | render_at_time, events, context, time, state, ... |
| `src/ui/tests/tree_workers.rs` | text_position, wheel_scrolling_keeps_controls_and_results_independent, text, output |
| `src/ui/theme.rs` | ctx, apply |

## Entry Points

- `src/ui/tests/path_tooltip.rs::path_tooltip_tall_content_scrolls_with_pointer_over_popup`
- `src/ui/tests/path_tooltip.rs::path_tooltip_file_clicks_and_context_menu_keep_actions`
- `src/ui/tests/tree_workers.rs::wheel_scrolling_keeps_controls_and_results_independent`

## Connected Communities

- **ui +2 dirs · result_text_stays_inside_its_cl…** (4 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui · filter_change_expands_ancestors…** (1 cross-edges)
- **ui +1 dirs** (1 cross-edges)
- **ui/tests · text_position** (1 cross-edges)
- **ui · draw_folder_tree** (1 cross-edges)
- **ui +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-49")
explore(operation:"context", task:"understand ui · render_at_time", format:"gcx")
relations(operation:"usages", target:{symbol:"src/ui/tests/path_tooltip.rs::path_tooltip_tall_content_scrolls_with_pointer_over_popup"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
