---
name: gortex-ui-applicationstate
description: "Work in the ui · ApplicationState area — 128 symbols across 9 files (68% cohesion)"
---

# ui · ApplicationState

128 symbols | 9 files | 68% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/controls.rs`
- `src/ui/controls_style.rs`
- `src/ui/dialog_layout.rs`
- `src/ui/dialogs.rs`
- `src/ui/mod.rs`
- `src/ui/state.rs`
- `src/ui/tests/mod.rs`
- `src/ui/theme.rs`
- `src/ui/workflows.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/controls.rs` | draw_drive_group, menu_item, actions, ui, time, ... |
| `src/ui/controls_style.rs` | input_frame |
| `src/ui/dialog_layout.rs` | label, path_display_label |
| `src/ui/dialogs.rs` | show_modes, draw_top_bar, actions, actions, ui, ... |
| `src/ui/mod.rs` | pending_scan, setup_pending, pending_scan_target, ApplicationState, SetDriveFilter, ... |
| `src/ui/state.rs` | draft_drive_selected, scan_cancel_controls_enabled, drive, filter_drives |
| `src/ui/tests/mod.rs` | state |
| `src/ui/theme.rs` | card_frame |
| `src/ui/workflows.rs` | begin_scan, handle_scan_event, event, request, kind |

## Connected Communities

- **ui +3 dirs** (19 cross-edges)
- **ui · wrapped_job** (7 cross-edges)
- **ui · draw_missing_file_notice** (3 cross-edges)
- **ui +2 dirs · result_text_stays_inside_its_cl…** (2 cross-edges)
- **ui · scan_menu_items** (1 cross-edges)
- **ui +2 dirs · new** (1 cross-edges)
- **ui · draw_scan_group** (1 cross-edges)
- **ui · draw_scan_filter_bar** (1 cross-edges)
- **ui · render_at_time** (1 cross-edges)
- **ui · draw_folder_tree** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-52")
explore(operation:"context", task:"understand ui · ApplicationState", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
