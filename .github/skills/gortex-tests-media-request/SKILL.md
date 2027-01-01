---
name: gortex-tests-media-request
description: "Work in the tests · media_request area — 73 symbols across 1 files (88% cohesion)"
---

# tests · media_request

73 symbols | 1 files | 88% cohesion

## When to Use

Use this skill when working on files in:
- `tests/scanner.rs`

## Key Files

| File | Symbols |
|------|---------|
| `tests/scanner.rs` | progress_interval_elapsed, event, run, unavailable_drive_preserves_previously_indexed_entries, parent_components_make_a_scope_unverified_and_preserve_the_index, ... |

## Entry Points

- `tests/scanner.rs::spawned_scans_wait_at_the_global_gate`
- `tests/scanner.rs::cancellation_at_reconcile_checkpoint_rolls_back_index_and_scan_state`
- `tests/scanner.rs::recursive_scans_return_only_their_mode_and_skip_excluded_directories`
- `tests/scanner.rs::inaccessible_directory_keeps_indexed_entries_and_warns`
- `tests/scanner.rs::parent_components_make_a_scope_unverified_and_preserve_the_index`

## Connected Communities

- **ui +4 dirs** (17 cross-edges)
- **index +2 dirs · open** (11 cross-edges)
- **index +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-55")
explore(operation:"context", task:"understand tests · media_request", format:"gcx")
relations(operation:"usages", target:{symbol:"tests/scanner.rs::spawned_scans_wait_at_the_global_gate"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
