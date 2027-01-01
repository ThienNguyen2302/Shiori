---
name: gortex-ui-tests-render-dialogs
description: "Work in the ui/tests · render_dialogs area — 47 symbols across 1 files (93% cohesion)"
---

# ui/tests · render_dialogs

47 symbols | 1 files | 93% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/tests/dialog_layout.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/tests/dialog_layout.rs` | confirmation_has_spacious_full_width_actions, events, scan_popup_does_not_move_when_paths_grow_from_one_row_to_two, text, time, ... |

## Entry Points

- `src/ui/tests/dialog_layout.rs::dialogs_bound_painted_text_at_each_supported_width`
- `src/ui/tests/dialog_layout.rs::path_tooltip_keeps_complete_unicode_text_and_count_rows_are_stable`
- `src/ui/tests/dialog_layout.rs::long_missing_notice_keeps_dismiss_visible_and_clickable`
- `src/ui/tests/dialog_layout.rs::scanning_progress_has_an_inset_bar_and_aligned_cancel`

## Connected Communities

- **ui · render_at_time** (1 cross-edges)
- **ui · wrapped_job** (1 cross-edges)
- **ui · draw_missing_file_notice** (1 cross-edges)
- **ui +3 dirs** (1 cross-edges)
- **ui · ApplicationState** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-46")
explore(operation:"context", task:"understand ui/tests · render_dialogs", format:"gcx")
relations(operation:"usages", target:{symbol:"src/ui/tests/dialog_layout.rs::dialogs_bound_painted_text_at_each_supported_width"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
