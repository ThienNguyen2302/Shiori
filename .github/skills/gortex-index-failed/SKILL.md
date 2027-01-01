---
name: gortex-index-failed
description: "Work in the index · failed area — 103 symbols across 1 files (82% cohesion)"
---

# index · failed

103 symbols | 1 files | 82% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/repair.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/repair.rs` | report, path, missing_association_codes_are_recognized, request, missing_file, ... |

## Connected Communities

- **ui +4 dirs** (1 cross-edges)
- **index · reconcile_ref** (1 cross-edges)
- **index +3 dirs** (1 cross-edges)
- **index · verify_missing_parent** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-12")
explore(operation:"context", task:"understand index · failed", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
