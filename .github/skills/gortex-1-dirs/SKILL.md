---
name: gortex-1-dirs
description: "Work in the . +1 dirs area — 26 symbols across 2 files (100% cohesion)"
---

# . +1 dirs

26 symbols | 2 files | 100% cohesion

## When to Use

Use this skill when working on files in:
- ``
- `tests/test_file_length_hook.py`

## Key Files

| File | Symbols |
|------|---------|
| `` | replace, lower |
| `tests/test_file_length_hook.py` | name, setUp, test_git_failure_is_reported, baseline, lines, ... |

## How to Explore

```
analyze(operation:"communities", id:"community-62")
explore(operation:"context", task:"understand . +1 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
