# Scan Flow UX Revision Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the separate target-then-scan interaction with direct Scan dropdown actions, and provide a responsive, cancellable progress popup for every active scan.

**Architecture:** Keep scan orchestration in the existing `ApplicationState` reducer and `App::execute_effects` pipeline. Persist All/custom targets before starting requests; reuse existing confirmation, one-shot same-user UAC handoff, staged worker, and transactional reconciliation. Derive popup visibility from the active scan job and keep that job alive until a terminal worker event.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, Cargo, existing `ScanRequest`/`ScanEvent` worker and SQLite index.

**Spec:** [`docs/superpowers/specs/2026-12-09-scan-flow-ux-design.md`](../specs/2026-12-09-scan-flow-ux-design.md) and its base [`docs/superpowers/specs/2026-12-04-rustyfiles-shiori-integration-design.md`](../specs/2026-12-04-rustyfiles-shiori-integration-design.md). Drive-rooted Folder Tree merging and auto-expansion are covered separately in [`docs/superpowers/plans/2026-12-13-drive-rooted-folder-tree.md`](./2026-12-13-drive-rooted-folder-tree.md).

## Global Constraints

- The scan control is a **Scan** dropdown with **All available drives** and **Choose a folder/drive…**.
- A successful custom selection is validated and persisted, aligns drive/folder filters, resets pagination, and immediately requests its scan.
- Picker cancellation retains the previous target, filters, pagination, and status; picker, validation, and persistence failures do not start a scan.
- **Rescan** scans only the current target for the active mode. If it is absent/invalid, report an error and do not start; if a persisted custom path is no longer verifiable, report that clearly and preserve its unverified indexed entries. Never silently widen a Rescan to All.
- **Rescan selected folder** remains beside result actions.
- Standard privilege uses exactly **Full Scan (Administrator)**, **Standard Scan**, and **Cancel**; an already-elevated scan starts directly.
- The progress popup shows mode, target/scope, status, scanned count/current path when available, an animated indeterminate bar, and **Cancel**.
- The popup close control and **Cancel** request cancellation; keep the popup visible until a terminal worker event and do not commit cancelled staged results.
- Keep the one-shot `runas` handoff, same Windows-user identity and consent checks, exact native mode/scopes, and no top-bar Relaunch control.
- Custom scans reconcile only verified portions of the requested target and active mode; preserve all out-of-scope and unverified entries.
- Keep missing-file notice, verified direct-parent refresh, verified cross-mode missing-subtree cleanup, and the rule that original files are never deleted.
- The **Type** filter lists only categories the scanner indexes: Media = All/Image/Video; Docs = All/Document.
- The result action toolbar wraps or scrolls at narrow widths so no button label is clipped.
- Keep the UI in `horizontal_wrapped` and scrollable at narrow widths; do not add dependencies or restructure unrelated application modules.
- Do not stage or commit changes; staging/commit permission was denied.

## Review Focus

- An empty or stale available-root list must not start a scan and must report that no roots are available; test the no-root All request in Task 1.
- A custom picker cancellation must not persist a target, alter filters/page, change status, or queue a scan; test all state in Task 1.
- A target-persistence failure after a custom selection must not begin a scan or partially apply the target's filters; test this in Task 1.
- A cancellation request must not hide the popup or clear the active job before the worker's terminal event; both controls must disable duplicates, and cancellation at reconciliation must discard staged changes without altering live SQLite entries or scan state; test both controls and the commit checkpoint in Task 2.
- An elevated or handoff-resumed scan must display the exact mode and native scopes requested, not substitute the saved UI target; test the request carried by the active job in Task 2.

---

### Task 1: Direct scan actions and target flow

**Files:**
- Modify: `src/ui.rs` (`ApplicationAction`, `ApplicationState` scan-target transitions, scan controls, result toolbar, and reducer tests)
- Modify: `tests/scanner.rs` (missing/unverifiable custom-root preservation regression test)

**Interfaces:**
- Consumes: `ScanTarget`, `scan_request`, `ApplicationEffect::PersistScanTarget`, `request_scan`, and the existing scan confirmation/elevation flow.
- Produces: direct Scan dropdown actions for All and custom selection; a direct Rescan action; a custom picker selection that proceeds into the existing scan pipeline after target persistence.

- [ ] **Step 1: Add failing reducer tests for direct target-to-scan flow**

Add these tests to the existing `ui.rs` test module. The elevated test proves a successful custom selection reaches `StartScan` after the persistence result without another user action; the standard test proves the same selection reaches the existing confirmation instead.

```rust
#[test]
fn elevated_custom_picker_selection_starts_after_target_persistence() {
    let mut state = initialized_state(Mode::Media);
    let folder = PathBuf::from(r"C:\Photos\Summer");
    let target = ScanTarget::Custom(folder.clone());
    state.reduce(ApplicationAction::RequestCustomPicker);
    state.reduce(ApplicationAction::CustomPicked(folder.clone()));
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::PersistScanTarget(target.clone())]
    );

    state.reduce(ApplicationAction::ScanTargetPersisted(target));

    let expected = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(folder)],
    };
    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::StartScan { request, kind: ScanKind::Full }]
            if request == &expected
    ));
    assert!(state.pending_scan.is_none());
}

#[test]
fn standard_custom_picker_selection_reaches_confirmation_after_persistence() {
    let mut state = ApplicationState::new(true, drives(), drives(), [false, false]);
    state.admin_status = AdminStatus::Standard;
    let folder = PathBuf::from(r"C:\Photos");
    let target = ScanTarget::Custom(folder.clone());
    state.reduce(ApplicationAction::RequestCustomPicker);
    state.reduce(ApplicationAction::CustomPicked(folder.clone()));
    state.reduce(ApplicationAction::ScanTargetPersisted(target));

    assert_eq!(
        state.pending_scan,
        Some(ScanRequest {
            mode: Mode::Media,
            scopes: vec![ScanScope::Recursive(folder.clone())],
        })
    );
    assert_eq!(state.drive_filter, Some(drives()[0].clone()));
    assert_eq!(state.parent_filter, Some(folder));
    assert_eq!(state.page_index, 0);
    assert!(state.effects.is_empty());
}
```

- [ ] **Step 2: Run the focused tests and confirm they fail**

Run: `cargo test --lib custom_picker_selection`

Expected: the elevated case currently has no `StartScan` effect after target persistence; the standard case currently does not populate `pending_scan`.

- [ ] **Step 3: Test All, empty roots, picker cancellation, and persistence failure**

Update/add reducer tests with these exact expectations:

```rust
#[test]
fn choosing_all_persists_then_requests_all_available_roots() {
    let mut state = initialized_state(Mode::Docs);
    state.reduce(ApplicationAction::ChooseAll);
    assert_eq!(
        state.effects,
        vec![ApplicationEffect::PersistScanTarget(ScanTarget::All)]
    );

    state.reduce(ApplicationAction::ScanTargetPersisted(ScanTarget::All));

    assert!(matches!(
        state.effects.as_slice(),
        [ApplicationEffect::StartScan { request, kind: ScanKind::Full }]
            if request.mode == Mode::Docs
                && request.scopes == drives().into_iter()
                    .map(ScanScope::Recursive)
                    .collect::<Vec<_>>()
    ));
}

#[test]
fn all_scan_with_no_available_roots_reports_error_without_starting() {
    let mut state = ApplicationState::new(true, Vec::new(), Vec::new(), [false, false]);
    state.admin_status = AdminStatus::Elevated;
    state.reduce(ApplicationAction::ChooseAll);
    state.reduce(ApplicationAction::ScanTargetPersisted(ScanTarget::All));

    assert!(state.pending_scan.is_none());
    assert!(state.effects.is_empty());
    assert!(state.status_is_error);
    assert!(state.status_message.contains("no available drive roots"));
}

#[test]
fn rescan_with_invalid_custom_target_reports_error_without_fallback() {
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"..\missing"));
    state.reduce(ApplicationAction::RequestFullRescan);

    assert!(state.status_is_error);
    assert!(state.effects.is_empty());
    assert!(state.pending_scan.is_none());
    assert!(state.status_message.contains("invalid"));
}

#[test]
fn scan_with_no_verified_targets_reports_preserved_index() {
    let mut state = initialized_state(Mode::Media);
    state.scan_target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));
    let existing = entry(r"C:\Photos\old.jpg", Mode::Media, Category::Image);
    state.reduce(ApplicationAction::PageLoaded(QueryPage {
        entries: vec![existing.clone()],
        total: 1,
    }));
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);
    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Finished(ScanResult {
        mode: Mode::Media,
        entries: Vec::new(),
        verified_directories: Vec::new(),
        unverified_paths: vec![PathBuf::from(r"C:\Photos")],
        warnings: vec![r"C:\Photos: path not found".to_owned()],
    })));

    assert!(state.status_message.contains("could not be verified"));
    assert!(state.status_message.contains("preserved"));
    assert_eq!(state.results, vec![existing]);
}
```

Extend `cancelling_custom_picker_leaves_target_filters_page_and_status_unchanged` to assert that after cancellation `pending_scan_target` is `None`, `pending_scan` is `None`, and no `PersistScanTarget`/`StartScan` effect exists. Extend `target_persistence_failure_keeps_the_previous_target_and_filters` to assert there is no pending scan.

Rewrite `custom_target_filters_and_pagination_change_only_when_scan_is_confirmed`: once a custom scan is requested, assert the drive/folder filters and page/selection are aligned/reset before the standard-privilege confirmation is shown. Cover both the immediate custom-picker flow and a later **Rescan** of the saved custom target. Then assert cancelling the confirmation does not undo the already-confirmed target or filters.

Add `missing_custom_root_warns_and_preserves_indexed_entries` to `tests/scanner.rs`: seed the index by scanning and reconciling a temporary custom root containing `old.jpg`; remove that temporary root; scan the same exact root; assert the scan finishes with warnings and no verified directories; reconcile the result; then assert `old.jpg` remains indexed. The test must use a temp-directory path and must not use `Path::exists()` as a substitute for scan verification.

- [ ] **Step 4: Run the new focused tests and confirm the missing behaviors fail**

Run: `cargo test --lib choosing_all_persists`

Expected: the current All action persists but does not request a scan; the no-root case must also prove no scan is queued.

Run: `cargo test --lib cancelling_custom_picker`

Expected: existing cancellation assertions pass, and the new assertions prove there is no target persistence or scan effect.

Run: `cargo test --lib rescan_with_invalid_custom_target`

Expected: the current request path reports an invalid target and queues no scan; no fallback-to-All behavior is allowed.

Run: `cargo test --lib scan_with_no_verified_targets`

Expected: completion with no verified scan directories reports preservation instead of an ordinary successful scan.

- [ ] **Step 5: Route persisted targets into scan requests**

In the reducer:

1. Keep `RequestCustomPicker` asynchronous and leave state unchanged until a picker result arrives.
2. On `CustomPicked(path)`, validate and persist `ScanTarget::Custom(path)` as today.
3. On `ScanTargetPersisted(target)`, clear `pending_scan_target`, apply the target, reset pagination and selection for a custom target, align its drive/folder filters, then call the existing full-scan request path.
4. Make `ChooseAll` persist `ScanTarget::All`; after successful persistence, resolve the available-root snapshot and request it immediately. If no roots are available, report an error and do not queue a worker.
5. In `request_scan`, align filters, reset pagination, clear selection, and invalidate the query for every `Some(ScanTarget::Custom(_))` filter target before branching to the standard confirmation or elevated start. Remove duplicate custom filter alignment from `queue_scan_start`; a custom Rescan must be aligned before its confirmation too.
6. Keep `RequestFullRescan` as an exact-current-target request. If no target is set or `scan_request` rejects it, show a clear error and do not queue a worker. Do not silently substitute All for an invalid target.
7. If a custom target path has disappeared or is inaccessible, continue to scan only that exact path. When the result has no verified directories, show a clear “scan target could not be verified; existing index entries were preserved” status and surface the warnings. Rely on verified-directory reconciliation; do not preflight with `Path::exists()` or widen the scope.
8. Keep `CustomPickerCancelled` a no-op apart from clearing picker-pending state. Persistence failure must leave the prior target and filters unchanged and must not request a scan.
9. Preserve the existing standard-privilege confirmation and elevated immediate-start decisions in `request_scan`.

- [ ] **Step 6: Replace separate target/Scan controls and move selected-folder rescan**

In `draw_scan_filter_bar`, replace selectable **All**, **Custom…**, and the separate mode-dependent Scan/Rescan button with a **Scan** menu containing **All available drives** and **Choose a folder/drive…**. Keep the menu choices enabled whenever scan controls are idle; selecting All with no roots must reach the reducer and show its clear error rather than appear inert. Disable both choices while controls are busy. Keep **Rescan** as a direct button calling the existing current-target request. Move **Rescan selected folder** from the scan bar to `draw_results_toolbar` beside file actions; retain the same selection guard and `RequestFolderRescan` reducer action.

- [ ] **Step 7: Run focused reducer tests**

Run:

```powershell
cargo test --lib custom_picker_selection
cargo test --lib choosing_all_persists
cargo test --lib all_scan_with_no_available_roots
cargo test --lib rescan_with_invalid_custom_target
cargo test --lib scan_with_no_verified_targets
cargo test --lib cancelling_custom_picker
cargo test --lib target_persistence_failure
cargo test --lib ui::tests
cargo test --test scanner missing_custom_root_warns_and_preserves_indexed_entries
```

Expected: all selected tests pass; All and custom options progress directly to the existing confirmation or start effect after persistence, with no follow-up click. A missing custom root never broadens the scan, reports that the target could not be verified, and cannot remove unverified index entries.

---

### Task 2: Scan progress popup and terminal cancellation

**Files:**
- Modify: `src/ui.rs` (`ActiveJob::Scan`, `begin_scan`, scan reducer handling, popup rendering, and reducer tests)
- Modify: `tests/scanner.rs` (explicit staged addition/deletion rollback assertions)

**Interfaces:**
- Consumes: `ScanRequest`, `ScanEvent`, the existing shared cancellation flag, and Task 1's direct scan actions.
- Produces: `ActiveJob::Scan { scopes: Vec<ScanScope>, .. }` retaining exact request scopes; `scan_popup_close_action(open: bool) -> Option<ApplicationAction>`; and a progress popup shown only while a scan job is active, remaining visible until a terminal worker event.

- [ ] **Step 1: Add failing tests for cancellation remaining active**

Add a test for the close-control mapping. The implementation will route the egui window's `open == false` state through this same helper used by the Cancel button:

```rust
#[test]
fn closing_scan_progress_popup_requests_cancellation() {
    assert!(matches!(
        scan_popup_close_action(false),
        Some(ApplicationAction::RequestCancellation)
    ));
    assert!(scan_popup_close_action(true).is_none());
}

#[test]
fn scan_cancellation_keeps_progress_active_until_worker_terminal_event() {
    let mut state = initialized_state(Mode::Media);
    state.reduce(ApplicationAction::RequestFullRescan);
    activate_queued_scan(&mut state);

    state.reduce(ApplicationAction::RequestCancellation);

    assert!(matches!(
        &state.active_job,
        Some(ActiveJob::Scan {
            cancel_requested: true,
            ..
        })
    ));
    assert!(state.is_busy());
    assert!(state.status_message.contains("waiting"));

    state.reduce(ApplicationAction::ScanEvent(ScanEvent::Cancelled));
    assert!(!state.is_busy());
    assert!(state.status_message.contains("preserved"));
}

#[test]
fn cancel_button_and_popup_close_signal_worker_and_disable_duplicates() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    for action in [
        ApplicationAction::RequestCancellation,
        scan_popup_close_action(false).unwrap(),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("index.sqlite");
        let index = crate::index::Index::open(&database).unwrap();
        let state = initialized_state(Mode::Media);
        let mut app = App::from_loaded(database, index, state, AdminStatus::Elevated);
        app.state.active_job = Some(ActiveJob::Scan {
            mode: Mode::Media,
            kind: ScanKind::Full,
            scopes: vec![ScanScope::Recursive(PathBuf::from(r"C:\Photos"))],
            count: 0,
            current_directory: None,
            cancel_requested: false,
        });
        let cancel = Arc::new(AtomicBool::new(false));
        app.active_cancel = Some(Arc::clone(&cancel));
        app.dispatch(action);

        assert!(cancel.load(Ordering::SeqCst));
        assert!(!app.state.scan_cancel_controls_enabled());
        assert!(matches!(
            &app.state.active_job,
            Some(ActiveJob::Scan {
                cancel_requested: true,
                ..
            })
        ));

        app.dispatch(ApplicationAction::RequestCancellation);
        assert!(cancel.load(Ordering::SeqCst));
        assert!(app.state.is_busy());
        assert!(!app.state.scan_cancel_controls_enabled());
    }
}

Import `App` and `ActiveJob` into the UI test module for this test. Each iteration constructs a real `App` with a temporary SQLite index and shared cancellation flag, so it verifies that both user inputs execute the `CancelWorker` effect rather than only testing reducer output.

Add a second test named `cancel_button_and_popup_close_discard_staged_sqlite_changes`. Import `std::fs`, `std::sync::mpsc`, `Index`, `ScanBoundary`, and `spawn_scan_and_reconcile_with_boundary`. Define a test-only `CommitGateBoundary` with `checkpoint: Sender<()>` and `release: Mutex<Receiver<()>>`; its `before_reconcile_commit` sends the checkpoint and blocks until it receives the release signal. For each source action—`ApplicationAction::RequestCancellation` (Cancel button) and `scan_popup_close_action(false)` (X-style close)—create a fresh temp directory and scan root, seed a temporary SQLite index with `old.jpg`, record its scan state, remove `old.jpg`, and create `new.jpg`. Spawn `spawn_scan_and_reconcile_with_boundary` with the gate and a shared `AtomicBool`, and construct an `App` whose `active_cancel` points to that same flag. Wait for the worker checkpoint, dispatch the source action, release the gate, receive the terminal event, and join the worker. Assert the terminal event is `ScanEvent::Cancelled`; reopen the database and assert the live entries still contain only `old.jpg`, `new.jpg` was not committed, and the prior scan state is unchanged. Run each source with a fresh temp directory so neither case can pass because of the other case's state.

#[test]
fn active_scan_retains_exact_unicode_request_scopes() {
    let mut state = initialized_state(Mode::Media);
    let path = PathBuf::from(r"C:\Photos\Été");
    let request = ScanRequest {
        mode: Mode::Media,
        scopes: vec![ScanScope::Recursive(path.clone())],
    };
    state.reduce(ApplicationAction::RequestScan(
        request,
        ScanKind::Full,
        Some(ScanTarget::Custom(path.clone())),
    ));
    activate_queued_scan(&mut state);

    assert!(matches!(
        &state.active_job,
        Some(ActiveJob::Scan { scopes, .. })
            if scopes == &vec![ScanScope::Recursive(path)]
    ));
}
```

- [ ] **Step 2: Run the close-control test and confirm it fails**

Run: `cargo test --lib scan_popup_close`

Expected: compilation fails because `scan_popup_close_action` and `scan_cancel_controls_enabled` are not implemented yet.

Run: `cargo test --lib active_scan_retains_exact_unicode_request_scopes`

Expected: compilation fails because `ActiveJob::Scan` does not yet retain its requested scopes.

- [ ] **Step 3: Preserve the full request in the active scan job**

Extend `ActiveJob::Scan` with `scopes: Vec<ScanScope>` alongside its mode, kind, count, current path, and cancellation flag. Populate it from `request.scopes.clone()` in `begin_scan` before sending `SpawnScan`. Use the retained scopes for popup target details; never reconstruct identity from display text or the mutable current target. Add `ApplicationState::scan_cancel_controls_enabled(&self) -> bool`, true only while a scan is active and cancellation has not been requested; use the same result to disable both popup cancellation controls and assert it becomes false after either trigger.

- [ ] **Step 4: Implement the scan progress popup**

Add `draw_scan_progress_popup(context, state, actions)`. Render it only for `Some(ActiveJob::Scan { .. })`; do not show it for repairs, pending confirmation, UAC launch, or an idle state. Show:

- active mode and exact requested scope/target;
- an animated indeterminate `egui::ProgressBar` without a percentage;
- current scan status, visited count, and current directory when present;
- **Cancel**, disabled once `cancel_requested` is true, with visible “Cancelling; waiting for the scan to stop…” feedback.

Render a custom title row with an X-style close button and **Cancel** button, both calling `scan_popup_close_action(false)`/`RequestCancellation` and both enabled only when `scan_cancel_controls_enabled()` is true. Using a custom close button lets the X-style control be disabled after cancellation begins. Do not clear the active job or hide the popup on either request. Render the popup from `App::update` after the main panels and confirmation window. Remove the scan-specific inline cancel control once the popup is available; keep repair cancellation behavior unchanged.

- [ ] **Step 5: Verify terminal events close the popup and retain status**

Add/extend state tests for `ScanEvent::Finished`, `ScanEvent::Cancelled`, `ScanEvent::Failed`, and `ScanWorkerClosed`. Each terminal path must clear the scan job (which hides the popup); cancellation/failure/disconnection must leave a visible explanatory status. Verify a cancellation request does not clear the job before any terminal action.

Add a test that reduces an elevated `RequestScan` carrying a Unicode custom path, activates the queued scan, and asserts the active job retains the exact `ScanScope::Recursive(PathBuf)` rather than a display-form path. This exercises the same start path used by a validated elevated handoff.

Extend `cancellation_at_reconcile_checkpoint_rolls_back_index_and_scan_state` in `tests/scanner.rs`. It must seed `old.jpg`, stage its deletion plus `new.jpg`, cancel at the reconcile checkpoint, and assert that the live index still contains only the original `old.jpg` entry, `new.jpg` was not committed, and scan state remains unchanged. In `ui.rs`, assert that both the Cancel-button action and the X-style close action reduce through `App::dispatch` to the same shared worker cancellation flag, both controls become disabled while cancellation is pending, and a duplicate cancel emits no effect. Since both inputs share this worker effect, the transaction-level test proves that either trigger cannot commit staged additions or deletions.

- [ ] **Step 6: Run scan lifecycle tests**

Run:

```powershell
cargo test --lib scan_popup_close
cargo test --lib scan_cancellation_keeps_progress_active
cargo test --lib active_scan_retains_exact_unicode_request_scopes
cargo test --lib cancel_button_and_popup_close_signal_worker
cargo test --lib cancel_button_and_popup_close_discard_staged_sqlite_changes
cargo test --lib scan_event
cargo test --lib scan_worker_closed
cargo test --lib ui::tests
cargo test --test scanner cancellation_at_reconcile_checkpoint_rolls_back_index_and_scan_state
```

Expected: the popup state follows the worker, the same progress details are available for standard/elevated/handoff scan starts, and terminal feedback remains in the status bar after the popup is gone.

---

### Task 3: Mode-dependent Type options

**Files:**
- Modify: `src/ui.rs` (derive the Type filter options from `Mode`, with reducer tests)

**Interfaces:**
- Consumes: `Mode` and the existing Type filter state.
- Produces: a Type option list that matches the categories the scanner indexes for the active mode.

- [ ] **Step 1: Add a failing Type-options test**

In `src/ui.rs`, add `type_options_follow_active_mode`: Media offers All/Image/Video; Docs offers All/Document, and neither mode lists Audio or Archive.

- [ ] **Step 2: Run the test and confirm it fails**

Run:

```powershell
cargo test --lib ui::tests::type_options_follow_active_mode
```

Expected: the test fails until the options are derived from the mode.

- [ ] **Step 3: Implement mode-derived Type options**

Derive the **Type** dropdown options from `Mode` (`src/ui.rs:1853–1854` already maps Media to Image/Video and Docs to Document). Do not add Audio or Archive, which the scanner does not index.

- [ ] **Step 4: Run the UI tests**

Run:

```powershell
cargo test --lib ui::tests
```

Expected: the Type-option test passes, and no existing test regresses.

---

### Task 4: Responsive polish, README, and complete verification

**Files:**
- Modify: `src/ui.rs` (wrapped control sizing, responsive tree/list rendering, result toolbar wrapping, and confirmation popup spacing)
- Modify: `README.md` (first launch/scans, Using Shiori actions, Folder Tree, and Administrator mode)
- Modify: `docs/superpowers/specs/2026-12-09-scan-flow-ux-design.md` and `docs/superpowers/specs/2026-12-04-rustyfiles-shiori-integration-design.md` to record exact-target Rescan behavior when its custom path is no longer verifiable

**Interfaces:**
- Consumes: Task 1's menu/direct actions, Task 2's worker-bound progress popup, and Task 3's Type options.
- Produces: a width-bounded custom target label; adjacent Scan/Rescan controls; a result toolbar that wraps or scrolls; compact, truncating tree/list rows and reachable file actions at narrow widths; user documentation matching the shipped interaction.


- [ ] **Step 1: Space and align the confirmation popup**

Update `draw_scan_confirmation` to use a comfortably sized non-resizable window, add spacing around its explanatory text, and render consistently sized vertically arranged buttons so labels do not wrap awkwardly. Preserve the exact three action labels and keep the native window close action equivalent to `CancelScanPrompt`.

- [ ] **Step 2: Refine wrapped controls and result responsiveness**

Keep the filters and scan controls in `horizontal_wrapped` inside the existing vertically scrollable control region. Give the custom-target label a fixed maximum width and truncate it cleanly while retaining the complete path on hover. Put the **Scan** dropdown and **Rescan** in one compact action group so they remain adjacent at ordinary widths; at narrower widths, move the whole group to a wrapped row rather than splitting the two actions or letting a long path push them apart. Keep **Rescan selected folder** with result actions.

Make result rendering responsive using the available width. In Flat List, retain Name and Folder when space allows, hide Modified and Type first, then Size at narrower widths, and show only the Name column at the narrowest widths. In Folder Tree, prioritize the folder/file name and compact or hide Size, Modified, and Type as width decreases. Bound long folder/file labels to their cells and truncate them with the complete path on hover; never use display text as the actionable path. Preserve the existing both-axis results scroll region and ensure the result toolbar wraps/scrolls so Open, Open with…, Open containing folder, Rescan selected folder, and pagination controls remain reachable. Manually resize the window while the tree and Flat List are visible to check that the content area itself scrolls or resizes without clipping, not just the top control bar.

- [ ] **Step 3: Update README scan workflow**

Replace the separate target-selection-then-Scan wording in `README.md`:

- Explain that the **Scan** dropdown's **All available drives** option immediately scans available roots, and **Choose a folder/drive…** opens the picker and continues directly into the scan flow after a successful selection.
- Explain picker cancellation as a no-op and target persistence/filter alignment/page reset after selection.
- Document direct **Rescan** of the exact current target and **Rescan selected folder** beside result actions. If the saved custom target is invalid, missing, or cannot be verified, explain that Shiori reports the problem, preserves unverified entries, and does not fall back to scanning All.
- Describe the progress popup fields, animated indeterminate bar, cancellation, and the fact the popup remains until the worker stops.
- Preserve the exact Admin confirmation choices, same-user/consent handoff behavior, no top-bar Relaunch control, and missing-file repair guarantees.
- Update the **Using Shiori** action list to match the dropdown and popup; do not claim a numeric percentage because the scanner reports no total.

- [ ] **Step 4: Run formatting and focused UI tests**

Run:

```powershell
cargo fmt --check
cargo test --lib ui::tests
```

Expected: formatting passes, and the Type-option and reducer/UI tests all pass.

- [ ] **Step 5: Run lint, full tests, and release build**

Run each command from the repository root and fix any failures before continuing:

```powershell
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Expected: all commands exit successfully. These checks cover scanner/index/repair invariants as well as the UI reducer; do not claim completion from a build alone.

- [ ] **Step 6: Manually verify Windows interactions**

On Windows, verify:

1. Scan > All available drives starts all currently available roots, and Rescan directly repeats the current target.
2. Scan > Choose a folder/drive… opens the native picker; selecting a drive root/folder persists the native target, aligns filters, resets the page, and immediately reaches either the standard Admin confirmation or an elevated start. Cancel the picker and confirm no state/status change.
3. Standard Scan, already-elevated scan, and a valid same-user elevated handoff each show the popup with correct mode/target/count/path.
4. Clicking **Cancel** and the popup X both show a cancelling state, keep the popup open while the worker is stopping, and close only after the terminal event; cancelled scans preserve the previous index.
5. Scan completion, worker failure, and picker/UAC cancellation leave accurate status; a different Windows account never starts the handed-off scan.
6. At normal and narrow widths, filters, Scan dropdown, and Rescan remain grouped; the target label truncates with the full path on hover; Flat List hides Modified/Type/Size progressively; tree names remain readable; long file/folder labels truncate with full-path hover; the result action toolbar wraps or scrolls without clipping; pagination remains reachable; and the confirmation popup has comfortable spacing.
7. Open a deleted indexed file and confirm the missing-file notice and existing verified index/tree cleanup; confirm inaccessible locations remain indexed and reported.
8. Confirm the Type dropdown shows All/Image/Video in Media and All/Document in Docs.

Expected: every action remains reachable without clipping/overlap, and only successful scans or verified repairs alter the index.
