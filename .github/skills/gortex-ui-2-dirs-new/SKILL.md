---
name: gortex-ui-2-dirs-new
description: "Work in the ui +2 dirs · new area — 47 symbols across 5 files (76% cohesion)"
---

# ui +2 dirs · new

47 symbols | 5 files | 76% cohesion

## When to Use

Use this skill when working on files in:
- `src/main.rs`
- `src/system/config.rs`
- `src/ui/app.rs`
- `src/ui/dialogs.rs`
- `src/ui/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/main.rs` | main, embedded_shiori_icon_has_transparent_rgba_pixels, shiori_icon_data |
| `src/system/config.rs` | database_path |
| `src/ui/app.rs` | new, admin_status, index, database_path, message, ... |
| `src/ui/dialogs.rs` | status, draw_admin_status, ui |
| `src/ui/mod.rs` | token, detected, process_sid, Failed, active_cancel, ... |

## Entry Points

- `src/main.rs::main`

## Connected Communities

- **ui +3 dirs** (6 cross-edges)
- **ui +4 dirs** (2 cross-edges)
- **index +2 dirs · open** (1 cross-edges)
- **ui · ApplicationState** (1 cross-edges)
- **ui · render_at_time** (1 cross-edges)
- **system · ConfigError** (1 cross-edges)
- **ui · wrapped_job** (1 cross-edges)
- **system · parse_scan_handoff_args** (1 cross-edges)
- **index +2 dirs · IndexError** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-34")
explore(operation:"context", task:"understand ui +2 dirs · new", format:"gcx")
relations(operation:"usages", target:{symbol:"src/main.rs::main"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
