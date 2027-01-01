---
name: gortex-index-2-dirs-open
description: "Work in the index +2 dirs · open area — 116 symbols across 5 files (82% cohesion)"
---

# index +2 dirs · open

116 symbols | 5 files | 82% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/mod.rs`
- `src/index/repair.rs`
- `src/ui/workflows.rs`
- `tests/index.rs`
- `tests/repair.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/mod.rs` | set_selected_drives, path, Index, connection, path, ... |
| `src/index/repair.rs` | mode, mode, open_containing_folder, RepairRequest, mode, ... |
| `src/ui/workflows.rs` | action, start_selected_repair |
| `tests/index.rs` | future_schema_version_is_rejected_without_migration, failed_version_one_migration_rolls_back_and_leaves_database_unchanged, persists_scan_target_without_overwriting_other_settings_and_rejects_malformed_values |
| `tests/repair.rs` | path, parent_refresh_does_not_confirm_a_reappearing_or_unverified_file_as_missing, filesystem, entries, scanner, ... |

## Entry Points

- `tests/repair.rs::verified_missing_parent_removes_its_subtree_in_both_modes_only`
- `tests/repair.rs::missing_file_with_existing_parent_refreshes_only_direct_active_mode_entries`
- `tests/repair.rs::repair_holds_the_scan_gate_while_the_injected_scanner_runs`
- `tests/repair.rs::parent_refresh_does_not_confirm_a_reappearing_or_unverified_file_as_missing`
- `tests/index.rs::persists_scan_target_without_overwriting_other_settings_and_rejects_malformed_values`

## Connected Communities

- **ui +4 dirs** (7 cross-edges)
- **index +2 dirs · IndexError** (4 cross-edges)
- **ui +3 dirs** (4 cross-edges)
- **index · failed** (2 cross-edges)
- **tests · ScannerBarrier** (1 cross-edges)
- **index · initialize_schema** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-53")
explore(operation:"context", task:"understand index +2 dirs · open", format:"gcx")
relations(operation:"usages", target:{symbol:"tests/repair.rs::verified_missing_parent_removes_its_subtree_in_both_modes_only"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
