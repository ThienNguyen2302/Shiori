---
name: gortex-tests-1-dirs
description: "Work in the tests +1 dirs area — 95 symbols across 3 files (85% cohesion)"
---

# tests +1 dirs

95 symbols | 3 files | 85% cohesion

## When to Use

Use this skill when working on files in:
- `src/scan/scanner.rs`
- `tests/repair.rs`
- `tests/scanner.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/scan/scanner.rs` | database_path, metadata, request, boundary, is_reparse_point, ... |
| `tests/repair.rs` | _cancel, GateObservedBoundary, request, scan_direct, scan_gate_waiting, ... |
| `tests/scanner.rs` | spawned_scan_sends_failed_as_its_terminal_event |

## Connected Communities

- **index +2 dirs · open** (1 cross-edges)
- **index · reconcile_ref** (1 cross-edges)
- **tests · media_request** (1 cross-edges)
- **ui +4 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-21")
explore(operation:"context", task:"understand tests +1 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
