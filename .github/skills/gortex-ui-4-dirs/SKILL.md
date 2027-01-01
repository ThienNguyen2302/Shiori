---
name: gortex-ui-4-dirs
description: "Work in the ui +4 dirs area — 109 symbols across 11 files (76% cohesion)"
---

# ui +4 dirs

109 symbols | 11 files | 76% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/mod.rs`
- `src/index/repair.rs`
- `src/scan/scanner.rs`
- `src/ui/app.rs`
- `src/ui/controls.rs`
- `src/ui/mod.rs`
- `src/ui/state.rs`
- `src/ui/tests/mod.rs`
- `src/ui/tests/tree_workers.rs`
- `tests/classification.rs`
- `tests/index.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/mod.rs` | query, folder_children, selected_drives, reconcile, removal_test_entry, ... |
| `src/index/repair.rs` | request, open_indexed_entry, database_path |
| `src/scan/scanner.rs` | Media, Video, classify_extension, extension, Document, ... |
| `src/ui/app.rs` | persist_setup, selected_drives |
| `src/ui/controls.rs` | actions, state, ui, draw_type_group |
| `src/ui/mod.rs` | SetCategory, category, category_label, 0 |
| `src/ui/state.rs` | parsed_month_filter, query_filter |
| `src/ui/tests/mod.rs` | category |
| `src/ui/tests/tree_workers.rs` | compact_folder_chain_merges_single_child_folders_without_files |
| `tests/classification.rs` | classify_extension_recognizes_each_supported_category |
| `tests/index.rs` | mode, scanned, path, reconciliation_treats_ascii_case_variants_as_the_same_folder, failed_reconciliation_rolls_back_deletions_insertions_and_scan_state, ... |

## Entry Points

- `tests/index.rs::query_searches_filters_and_pages_stably_with_mode_isolation`
- `tests/index.rs::parent_filter_is_recursive_component_safe_and_composes_with_filters_and_pages`
- `tests/index.rs::persists_entries_settings_and_distinguishes_empty_scan_from_unscanned`
- `tests/index.rs::reconciliation_replaces_only_exact_verified_directories_and_preserves_unverified_paths`
- `tests/index.rs::version_one_database_is_rekeyed_on_open_and_keeps_settings_and_scan_state`

## Connected Communities

- **index +2 dirs · open** (29 cross-edges)
- **index +2 dirs · IndexError** (8 cross-edges)
- **index +3 dirs** (6 cross-edges)
- **index · reconcile_ref** (3 cross-edges)
- **index · summary** (2 cross-edges)
- **ui · ApplicationState** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-54")
explore(operation:"context", task:"understand ui +4 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"tests/index.rs::query_searches_filters_and_pages_stably_with_mode_isolation"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
