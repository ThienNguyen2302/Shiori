---
name: gortex-index-reconcile-ref
description: "Work in the index · reconcile_ref area — 24 symbols across 1 files (70% cohesion)"
---

# index · reconcile_ref

24 symbols | 1 files | 70% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/mod.rs` | mode_key, parent, transaction, load_mode_paths, None, ... |

## Connected Communities

- **ui +4 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-4")
explore(operation:"context", task:"understand index · reconcile_ref", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
