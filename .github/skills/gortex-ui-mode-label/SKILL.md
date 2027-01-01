---
name: gortex-ui-mode-label
description: "Work in the ui · mode_label area — 69 symbols across 7 files (65% cohesion)"
---

# ui · mode_label

69 symbols | 7 files | 65% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/controls.rs`
- `src/ui/dialog_layout.rs`
- `src/ui/dialogs.rs`
- `src/ui/mod.rs`
- `src/ui/state.rs`
- `src/ui/theme.rs`
- `src/ui/workflows.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/controls.rs` | actions, state, ui, state, actions, ... |
| `src/ui/dialog_layout.rs` | label, path_display_label |
| `src/ui/dialogs.rs` | draw_setup, actions, actions, state, context, ... |
| `src/ui/mod.rs` | kind, update, label, 0, current_directory, ... |
| `src/ui/state.rs` | draft_drive_selected, drive, filter_drives, scan_cancel_controls_enabled |
| `src/ui/theme.rs` | card_frame |
| `src/ui/workflows.rs` | kind, request, handle_scan_event, begin_scan, event |

## Connected Communities

- **ui +3 dirs** (18 cross-edges)
- **ui · wrapped_job** (7 cross-edges)
- **ui · draw_missing_file_notice** (3 cross-edges)
- **ui +2 dirs · result_text_stays_inside_its_cl…** (2 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui · draw_folder_tree** (1 cross-edges)
- **ui +2 dirs · new** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-51")
explore(operation:"context", task:"understand ui · mode_label", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
