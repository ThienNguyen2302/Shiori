---
name: gortex-ui-wrapped-job
description: "Work in the ui · wrapped_job area — 37 symbols across 2 files (77% cohesion)"
---

# ui · wrapped_job

37 symbols | 2 files | 77% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/dialog_layout.rs`
- `src/ui/tests/dialog_layout.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/dialog_layout.rs` | ui, title, width, text, ui, ... |
| `src/ui/tests/dialog_layout.rs` | count, tall_path_first_popup_frame_has_no_empty_egui_tooltip, text, dialog_width_keeps_margins_and_caps_wide_viewports, events, ... |

## Connected Communities

- **index +2 dirs · open** (1 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui · render_at_time** (1 cross-edges)
- **ui/tests · render_dialogs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-36")
explore(operation:"context", task:"understand ui · wrapped_job", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
