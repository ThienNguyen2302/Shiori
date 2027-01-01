---
name: gortex-index-2-dirs-indexerror
description: "Work in the index +2 dirs · IndexError area — 76 symbols across 3 files (80% cohesion)"
---

# index +2 dirs · IndexError

76 symbols | 3 files | 80% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/mod.rs`
- `src/system/paths.rs`
- `tests/index.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/mod.rs` | error, validate_requester_sid, bytes, request, bytes, ... |
| `src/system/paths.rs` | decode_os_string, PathEncodingError, fmt, formatter, decode_path, ... |
| `tests/index.rs` | missing_consent_and_malformed_handoffs_are_rejected_without_consumption, discarding_a_handoff_removes_only_the_exact_token, invalid_handoff_token_or_sid_does_not_consume_the_saved_request, handoff_rejects_direct_and_invalid_recursive_scopes |

## Connected Communities

- **index +2 dirs · open** (4 cross-edges)
- **ui +4 dirs** (2 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-6")
explore(operation:"context", task:"understand index +2 dirs · IndexError", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
