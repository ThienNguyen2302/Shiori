---
name: gortex-index-3-dirs
description: "Work in the index +3 dirs area — 82 symbols across 7 files (58% cohesion)"
---

# index +3 dirs

82 symbols | 7 files | 58% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/folder_tree.rs`
- `src/index/mod.rs`
- `src/index/repair.rs`
- `src/scan/scanner.rs`
- `src/system/admin.rs`
- `src/system/paths.rs`
- `tests/scanner.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/folder_tree.rs` | Debug, Clone |
| `src/index/mod.rs` | Copy, remove_missing_subtree_ref, missing_path, remove_missing_subtree, removed, ... |
| `src/index/repair.rs` | entry |
| `src/scan/scanner.rs` | entries, scopes, 0, Entry, warnings, ... |
| `src/system/admin.rs` | ScanHandoffArgs, token, requester_sid |
| `src/system/paths.rs` | path, Disjoint, Ancestor, Equal, Descendant, ... |
| `tests/scanner.rs` | scopes, docs_request |

## Connected Communities

- **index · reconcile_ref** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-5")
explore(operation:"context", task:"understand index +3 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
