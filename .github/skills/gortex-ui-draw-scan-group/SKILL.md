---
name: gortex-ui-draw-scan-group
description: "Work in the ui · draw_scan_group area — 25 symbols across 4 files (74% cohesion)"
---

# ui · draw_scan_group

25 symbols | 4 files | 74% cohesion

## When to Use

Use this skill when working on files in:
- `src/ui/controls.rs`
- `src/ui/controls_style.rs`
- `src/ui/icons.rs`
- `src/ui/theme.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/ui/controls.rs` | draw_scan_menu_item, actions, ui, item, ui, ... |
| `src/ui/controls_style.rs` | target_chip_text, scan_group_frame, target_chip_frame, viewport_width, target_chip_visible, ... |
| `src/ui/icons.rs` | rect, painter, painter, color, paint_play, ... |
| `src/ui/theme.rs` | ui, R, add_contents, primary_scope |

## Connected Communities

- **ui +3 dirs** (3 cross-edges)
- **ui · wrapped_job** (2 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui · scan_menu_items** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-43")
explore(operation:"context", task:"understand ui · draw_scan_group", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
