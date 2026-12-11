# Scan Flow Validation Fix Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the scan-flow reducer tests assert the behavior already required by the scan UX spec, and restore a clean Rust formatting check without changing runtime behavior.

**Architecture:** Keep the fix in existing tests and use `rtk cargo fmt` for formatting. The reducer and scanner implementation remain unchanged; focused tests first pin the three intended state transitions, then the full suite, lint, and release build verify the result.

**Tech Stack:** Rust 2021, Cargo, egui/eframe, existing reducer tests in `src/ui.rs`.

**Spec:** [`docs/superpowers/specs/2026-12-09-scan-flow-ux-design.md`](../specs/2026-12-09-scan-flow-ux-design.md), especially custom-target filter timing and scan cancellation.

## Global Constraints

- Reset pagination and align the filters to a custom target when that target is accepted, before presenting any scan confirmation.
- A scan that verifies no directories keeps all existing index entries.
- Cancellation discards staged results and leaves the live index unchanged.
- An empty successful scan is distinct from an unscanned mode: an empty scan records completion only when at least one directory was verified.
- Do not change runtime behavior, add dependencies, or modify SQLite/scanner logic for this test-and-format fix.
- Do not stage or commit changes; leave the pre-existing dirty `rustyfiles` submodule untouched.

## File map

- `src/ui.rs`: Correct three reducer-test expectations and rename the custom-target test to describe when filter alignment occurs. Run rustfmt over the file.
- `tests/scanner.rs`: Apply only rustfmt's required layout change to the added missing-root regression test.

## Review Focus

- A saved custom target with stale drive/folder filters and a nonzero page aligns before standard confirmation; pin this in the custom-target reducer test.
- A scan finishing with no verified directories preserves the mode's prior scan state; pin this by comparing before and after.
- Repeated cancellation keeps the scan active but emits only one worker-cancellation effect; assert the first request before dispatching the duplicate.

---

### Task 1: Correct scan-flow tests and formatting

**Files:**
- Modify: `src/ui.rs` (three reducer tests and rustfmt output)
- Modify: `tests/scanner.rs` (rustfmt output only)

**Interfaces:**
- Consumes: `ApplicationState::reduce`, `ApplicationState::mode_scanned`, `ApplicationEffect::CancelWorker`, and the existing scan actions/events.
- Produces: passing assertions for custom-target filter timing, unverified-scan state preservation, and duplicate cancellation, with `cargo fmt --check` clean.

- [ ] **Step 1: Reproduce the three focused failures**

Run:

```powershell
rtk cargo test --lib custom_target_filters_and_pagination_change_only_when_scan_is_confirmed
rtk cargo test --lib scan_with_no_verified_targets_reports_preserved_index
rtk cargo test --lib scan_cancellation_keeps_progress_until_worker_terminal_event
```

Expected: each test fails at its stale assertion: custom filters are already aligned before confirmation; the initialized mode was already scanned and remains so; and the second reducer call clears the prior effect list before the test counts it.

- [ ] **Step 2: Update the custom-target test for pre-confirmation alignment**

Rename `custom_target_filters_and_pagination_change_only_when_scan_is_confirmed` to `custom_target_filters_align_before_standard_scan_confirmation`. After `RequestFullRescan`, keep the pending-request assertion and replace the old filter/page assertions with:

```rust
assert_eq!(state.drive_filter, Some(drives()[0].clone()));
assert_eq!(state.parent_filter, Some(PathBuf::from(r"C:\Photos")));
assert_eq!(state.page_index, 0);
assert!(state.query_dirty);
```

Keep the `ConfirmStandardScan` assertions and verify that the effect still carries the exact expected request. This checks the existing behavior without changing scan code.

- [ ] **Step 3: Assert that unverified completion preserves prior scan state**

In `scan_with_no_verified_targets_reports_preserved_index`, capture the state before starting the scan:

```rust
let scan_state_before = state.mode_scanned(Mode::Media);
```

After the `Finished` event, replace the assertion that the mode is unscanned with:

```rust
assert_eq!(state.mode_scanned(Mode::Media), scan_state_before);
```

Keep the status assertion that existing index entries were preserved.

- [ ] **Step 4: Assert the first cancellation effect before testing a duplicate**

In `scan_cancellation_keeps_progress_until_worker_terminal_event`, after the first `RequestCancellation`, assert that `state.effects` is exactly `[ApplicationEffect::CancelWorker]`, the job remains busy, and cancellation controls are disabled. Then dispatch the duplicate request and assert:

```rust
assert!(state.effects.is_empty());
assert!(state.is_busy());
assert!(!state.scan_cancel_controls_enabled());
```

Keep the terminal `ScanEvent::Cancelled` assertions to verify the job clears only after the worker responds.

- [ ] **Step 5: Format the Rust changes**

Run:

```powershell
rtk cargo fmt
rtk cargo fmt --check
```

Expected: `cargo fmt --check` exits successfully. Accept only formatter changes in `src/ui.rs` and `tests/scanner.rs`; do not make unrelated edits.

- [ ] **Step 6: Run focused and complete verification**

Run:

```powershell
rtk cargo test --lib custom_target_filters_align_before_standard_scan_confirmation
rtk cargo test --lib scan_with_no_verified_targets_reports_preserved_index
rtk cargo test --lib scan_cancellation_keeps_progress_until_worker_terminal_event
rtk cargo test
rtk cargo clippy --all-targets -- -D warnings
rtk cargo build --release
```

Expected: all focused tests and the full suite pass; Clippy and the release build exit successfully. Do not claim completion from the targeted tests alone.
