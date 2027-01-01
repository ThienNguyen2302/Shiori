---
name: gortex-ui-3-dirs
description: "Work in the ui +3 dirs area — 249 symbols across 15 files (83% cohesion)"
---

# ui +3 dirs

249 symbols | 15 files | 83% cohesion

## When to Use

Use this skill when working on files in:
- `src/index/mod.rs`
- `src/scan/scan_target.rs`
- `src/ui/app.rs`
- `src/ui/controls.rs`
- `src/ui/dialogs.rs`
- `src/ui/mod.rs`
- `src/ui/reducer.rs`
- `src/ui/results.rs`
- `src/ui/state.rs`
- `src/ui/tests/mod.rs`
- `src/ui/tests/query_repair.rs`
- `src/ui/tests/setup_scan.rs`
- `src/ui/tests/targets_actions.rs`
- `src/ui/tests/tree_workers.rs`
- `src/ui/workflows.rs`

## Key Files

| File | Symbols |
|------|---------|
| `src/index/mod.rs` | QueryPage, total, entries |
| `src/scan/scan_target.rs` | ScanTarget |
| `src/ui/app.rs` | start_custom_folder_picker, request, context, dispatch, drain_worker_messages, ... |
| `src/ui/controls.rs` | actions, draw_folder_scope_strip, ui, add_right, right_width, ... |
| `src/ui/dialogs.rs` | actions, context, open, scan_popup_close_action, state, ... |
| `src/ui/mod.rs` | 0, NextPage, RequestFolderRescan, 0, 0, ... |
| `src/ui/reducer.rs` | action, reduce |
| `src/ui/results.rs` | draw_results_actions, entry, draw_item_actions_menu, state, actions, ... |
| `src/ui/state.rs` | mode_scan_state, scan_controls_disabled, toggle_folder_expanded, target, consent_given, ... |
| `src/ui/tests/mod.rs` | path, initialized_state, drives, mode, activate_queued_scan, ... |
| `src/ui/tests/query_repair.rs` | completed_scan_exposes_bounded_warnings_without_replacing_live_results, overlapping_scan_and_repair_actions_are_refused, missing_file_notice_is_dismissible_and_refreshes_after_commit, search_filters_and_pagination_build_a_bounded_database_query, open_actions_use_lossless_selected_paths_and_repair_outcomes_refresh_results, ... |
| `src/ui/tests/setup_scan.rs` | standard_scan_and_rescan_wait_for_confirmation_for_both_modes, elevated_scan_starts_without_a_confirmation_prompt_for_each_mode, all_drive_scan_keeps_the_existing_result_filters, unknown_privilege_status_refuses_to_start_a_scan, cancelling_scan_confirmation_drops_the_frozen_request_without_starting, ... |
| `src/ui/tests/targets_actions.rs` | custom_picker_failure_is_visible_without_changing_the_confirmed_target, target_persistence_failure_keeps_the_previous_target_and_filters, state_with_selected_photo, open_with_and_filter_folder_actions_start_repair_requests, scan_with_no_verified_targets_reports_preserved_index, ... |
| `src/ui/tests/tree_workers.rs` | cancel_button_and_popup_close_signal_worker_and_disable_duplicates, scan_worker_closing_without_terminal_event_clears_the_job, elevated_scan_retains_exact_unicode_request_scopes, scan_cancellation_keeps_progress_until_worker_terminal_event |
| `src/ui/workflows.rs` | request_scan, filter_target, kind, kind, request, ... |

## Entry Points

- `src/ui/tests/query_repair.rs::search_filters_and_pagination_build_a_bounded_database_query`

## Connected Communities

- **ui · ApplicationState** (10 cross-edges)
- **index +2 dirs · open** (8 cross-edges)
- **ui +4 dirs** (7 cross-edges)
- **ui · filter_change_expands_ancestors…** (6 cross-edges)
- **ui +2 dirs · result_text_stays_inside_its_cl…** (5 cross-edges)
- **index +2 dirs · IndexError** (2 cross-edges)
- **ui · draw_missing_file_notice** (2 cross-edges)
- **ui +1 dirs** (1 cross-edges)
- **ui · wrapped_job** (1 cross-edges)
- **ui +2 dirs · new** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-39")
explore(operation:"context", task:"understand ui +3 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"src/ui/tests/query_repair.rs::search_filters_and_pagination_build_a_bounded_database_query"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
