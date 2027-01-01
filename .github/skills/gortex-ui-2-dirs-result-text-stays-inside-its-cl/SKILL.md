---
name: gortex-ui-2-dirs-result-text-stays-inside-its-cl
description: "Work in the ui +2 dirs · result_text_stays_inside_its_cl… area — 53 symbols across 4 files (84% cohesion)"
---

# ui +2 dirs · result_text_stays_inside_its_cl…

53 symbols | 4 files | 84% cohesion

## When to Use

Use this skill when working on files in:
- `src/system/format.rs`
- `src/ui/dialogs.rs`
- `src/ui/state.rs`
- `src/ui/tests/results_layout.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/system/format.rs` | sizes_use_readable_binary_units, format_size, bytes |
| `src/ui/dialogs.rs` | page_summary, state |
| `src/ui/state.rs` | folder, page, offset, store_folder_child_page, paths, ... |
| `src/ui/tests/results_layout.rs` | header_position, text_right, toolbar_actions_dispatch_only_when_enabled, state, width, ... |

## Entry Points

- `src/ui/tests/results_layout.rs::folder_tree_short_names_align_left_and_guides_use_actual_marker_bounds`
- `src/ui/tests/results_layout.rs::folder_tree_hierarchy_is_nested_left_aligned_and_clipped_to_name_cells`
- `src/ui/tests/results_layout.rs::result_text_stays_inside_its_clip_and_rows_keep_alignment`
- `src/ui/tests/results_layout.rs::folder_tree_capped_depth_guides_do_not_overlap_the_file_marker`

## Connected Communities

- **ui · render_at_time** (14 cross-edges)
- **ui · filter_change_expands_ancestors…** (2 cross-edges)
- **ui +1 dirs** (1 cross-edges)
- **ui +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-50")
explore(operation:"context", task:"understand ui +2 dirs · result_text_stays_inside_its_cl…", format:"gcx")
relations(operation:"usages", target:{symbol:"src/ui/tests/results_layout.rs::folder_tree_short_names_align_left_and_guides_use_actual_marker_bounds"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
