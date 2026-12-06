# Scan Flow and Missing-File Handling Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add responsive scan controls, native target selection, scan-time elevation with automatic same-user continuation, and a verified missing-file notice.

**Architecture:** Keep the existing egui reducer, `ScanRequest`, transactional scanner, SQLite index, and repair worker. Add explicit scan-target and pending-confirmation state, a native picker boundary, and a one-shot handoff stored in the existing settings table; the elevated process validates the requesting user and consent before consuming the request. Reuse verified-directory reconciliation and repair rather than replacing their safety checks.

**Tech Stack:** Rust 2021, egui/eframe 0.31.1, rusqlite 0.34.0, Windows shell/COM and token APIs, `windows-sys` 0.59.0.

## Global Constraints

- Implement only changes described in `docs/superpowers/specs/2026-12-04-rustyfiles-shiori-integration-design.md`.
- The existing integration plan has already been implemented; do not repeat it or import the `rustyfiles` workspace.
- The result remains one native Rust desktop application and executable.
- Only an explicit user request, including its validated elevated continuation, may start a scan.
- Consent is required before scanning; do not open the original user's index under a different Windows account.
- Use native `PathBuf` identity and existing component-aware helpers; never use display strings as paths.
- Preserve unverified, inaccessible, skipped, disconnected, and out-of-scope entries; stage and commit scan mutations transactionally.
- Do not follow directory links or reparse points. Preserve the existing direct-parent and missing-subtree repair rules.
- The current device must not run Cargo or Rust. Commands below are for the user's other Windows device with Rust and Cargo installed.
- Do not claim tests passed until their output is available. If validation on the other device fails, fix the failure before proceeding.
- Include `Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>` in implementation commits.

## File responsibilities and interfaces

- `src/scan_target.rs`: target representation and conversion to recursive `ScanRequest` scopes, with no UI or filesystem enumeration.
- `src/index.rs`: persist the confirmed target and consume an elevated handoff exactly once in the existing `settings` table; no schema migration.
- `src/picker.rs`: native Windows folder picker returning `Result<Option<PathBuf>, String>`; `None` means user cancellation only.
- `src/admin.rs`: current-user SID, UAC relaunch with a handoff token, and distinct cancellation/errors.
- `src/main.rs`: parse internal handoff arguments as `OsString`, reject another user before opening an index, then initialize the UI.
- `src/ui.rs`: target selection, consent, confirmation popup, responsive controls, scan handoff, missing-file notice, and state tests.
- `src/repair.rs`: report a confirmed missing file with the committed repair outcome; retain existing repair logic.
- `src/lib.rs`, `Cargo.toml`, `Cargo.lock`: export new modules and add only native Windows dependencies necessary for the picker and handoff.
- `tests/index.rs`, `tests/scanner.rs`, `tests/repair.rs`: focused persistence, scoped reconciliation, and repair tests.
- `README.md`: describe the changed user-facing workflow.

Shared contracts:

```rust
// src/scan_target.rs
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanTarget {
    All,
    Custom(std::path::PathBuf),
}

pub fn scan_request(
    mode: crate::scanner::Mode,
    target: &ScanTarget,
    available_roots: &[std::path::PathBuf],
) -> Result<crate::scanner::ScanRequest, String>;

// src/picker.rs
pub fn pick_folder() -> Result<Option<std::path::PathBuf>, String>;

// src/index.rs: use binary native-path encoding, not display text.
pub fn scan_target(&self) -> Result<Option<ScanTarget>, IndexError>;
pub fn set_scan_target(&mut self, target: &ScanTarget) -> Result<(), IndexError>;
```

`scan_request` snapshots the available roots for All, rejects an empty or unsafe target, and returns only `ScanScope::Recursive` scopes. An absent saved target is a legacy setting, not a malformed value: present All as the default without starting a scan. An invalid saved value is an error, not a default.

---

### Task 1: Target persistence and scoped reconciliation

**Files:** Create `src/scan_target.rs`; modify `src/lib.rs`, `src/index.rs`, `tests/index.rs`, and `tests/scanner.rs`.

**Interfaces:** Produces `ScanTarget`, `scan_request`, `Index::scan_target`, and `Index::set_scan_target` as declared above. Consumes existing `encode_path`, `decode_path`, `compare_paths`, and `ScanRequest`.

- [ ] Add the following unit tests in `src/scan_target.rs`. Import `super::*`, `std::path::PathBuf`, and `crate::scanner::{Mode, ScanScope}`:

```rust
#[cfg(windows)]
#[test]
fn all_snapshots_available_roots_and_rejects_an_empty_set() {
    let roots = vec![PathBuf::from(r"C:\"), PathBuf::from(r"D:\")];
    let request = scan_request(Mode::Docs, &ScanTarget::All, &roots).unwrap();
    assert_eq!(request.mode, Mode::Docs);
    assert_eq!(
        request.scopes,
        roots.into_iter().map(ScanScope::Recursive).collect::<Vec<_>>()
    );
    assert!(scan_request(Mode::Docs, &ScanTarget::All, &[]).is_err());
}

#[test]
#[cfg(windows)]
fn custom_scans_only_the_exact_folder_and_rejects_relative_paths() {
    let folder = PathBuf::from(r"C:\Photos\Summer");
    let target = ScanTarget::Custom(folder.clone());
    let request = scan_request(Mode::Media, &target, &[]).unwrap();
    assert_eq!(request.scopes, vec![ScanScope::Recursive(folder)]);
    assert!(scan_request(
        Mode::Media,
        &ScanTarget::Custom(PathBuf::from(r"..\unsafe")),
        &[]
    ).is_err());
}
```

- [ ] On the other device, run `cargo test --lib scan_target`; expect compilation to fail until the module exists. Add `pub mod scan_target;` to `src/lib.rs`.
- [ ] Implement `scan_request`: check every root is absolute and contains no `Component::ParentDir`; return `Err` for an empty root set or malformed custom path. Preserve the supplied native `PathBuf`s and active `Mode`; do not canonicalize, enumerate, or follow links.
- [ ] Add an index integration test using `tempfile::tempdir`, `Index::open`, `set_scan_target`, and `scan_target`: save `ScanTarget::Custom(directory.path().join("Photos"))`, reopen the index, and assert equality; repeat with `ScanTarget::All`. Seed a malformed setting through `rusqlite::Connection` and assert `scan_target()` returns `Err`.
- [ ] Store the target as one settings value: byte `0` for All, byte `1` followed by `encode_path(path)` for Custom. Decode exactly those forms, reject trailing data for All, invalid encodings, relative paths, and parent components. Use an upsert transaction and preserve existing consent and `selected_drives` settings for upgrade compatibility.
- [ ] Add a `tests/index.rs` reconciliation test using existing `entry` and `scanned` helpers. Seed a stale and a current Media file under `Photos`, one Media file under sibling `Photos-old`, and one Docs file under `Photos`. Reconcile a Media result whose only verified directory is `Photos` and contains the current file. Assert the stale file is gone, sibling and Docs files remain, and an entry under an explicitly unverified subfolder remains.
- [ ] On the other device, run `cargo test --lib scan_target`, `cargo test --test index`, and `cargo test --test scanner`. Expect all to pass. Commit only the task files.

### Task 2: Native folder picker and responsive scan bar

**Files:** Create `src/picker.rs`; modify `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, and `src/ui.rs`.

**Interfaces:** Consumes Task 1 contracts. Produces `picker::pick_folder() -> Result<Option<PathBuf>, String>` and reducer actions `ChooseAll`, `RequestCustomPicker`, `CustomPicked(PathBuf)`, `CustomPickerCancelled`, and `CustomPickerFailed(String)`.

- [ ] Add reducer tests in the existing `src/ui.rs` test module: selecting `CustomPicked(path)` sets `ScanTarget::Custom(path)`, sets the target drive filter, sets the recursive parent filter for a folder, resets `page_index` to zero, and marks the query dirty. Repeat with a drive root and assert the parent filter is `None`. Send `CustomPickerCancelled` and assert target, filters, page, and status are unchanged; send `CustomPickerFailed("injected".into())` and assert a visible error without changing the target.
- [ ] On the other device, run `cargo test --lib custom_picker`; expect missing actions or state to fail compilation.
- [ ] Implement a Windows `IFileOpenDialog` adapter with `FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM`, obtaining `SIGDN_FILESYSPATH` as UTF-16 and converting it to `PathBuf` without loss. Map `HRESULT_FROM_WIN32(ERROR_CANCELLED)` to `Ok(None)` and all other COM failures to `Err` containing the operation and HRESULT. Release COM interfaces and allocated strings on every path; balance COM initialization only when this function initialized it. The non-Windows adapter returns an explicit unsupported error.
- [ ] Use a Windows COM binding with owned interface wrappers rather than hand-written vtables. Add Windows-only `windows = { version = "=0.59.0", features = ["Win32_Foundation", "Win32_System_Com", "Win32_UI_Shell"] }` and regenerate `Cargo.lock` on the other device. Preserve existing `windows-sys` usage for the rest of the app. Run the picker on a dedicated STA thread and deliver its result through a channel so an existing UI-thread COM apartment cannot break the dialog.
- [ ] Add a picker effect to `ApplicationEffect`; translate the result into exactly one of the three picker-result actions. Do not change state before the picker returns. Persist the target only after a successful selection; surface a persistence failure and keep the previously confirmed target.
- [ ] Replace the old separate filter/scan rows and drive-checkbox expander with one `ui.horizontal_wrapped` containing compact filters, **All**, **Custom…**, target label, **Scan** or **Rescan**, and active-scan **Cancel**. Use bounded/truncated display text with full path on hover; it must not replace the stored path. Keep the existing results toggle, selection/actions, progress, warnings, and pagination.
- [ ] Wrap the controls in a vertically scrollable region when window height is constrained; retain both-axis result scrolling and make secondary columns compact or collapsible. Keep every action reachable at narrow sizes and do not retain the old drive-selection layout.
- [ ] On the other device, run `cargo test --lib custom_picker` and `cargo test --lib ui::tests`. Manually pick a drive root and a folder, cancel the picker, inject or reproduce a picker failure, and resize the window; verify no action is clipped. Commit only the task files.

### Task 3: Scan confirmation and elevated one-shot continuation

**Files:** Modify `src/admin.rs`, `src/index.rs`, `src/main.rs`, `src/ui.rs`, `Cargo.toml`, and `tests/index.rs`.

**Interfaces:** Consumes `scan_request` and `Index::consent_given`. The reducer owns `pending_scan: Option<ScanRequest>` and actions `RequestScan`, `ConfirmStandardScan`, `ConfirmAdminScan`, and `CancelScanPrompt`. Add an effect carrying the exact frozen `ScanRequest` for elevation. The handoff consists of an unpredictable one-time token, the requester's Windows SID, the active mode, and the complete native-path scope list.

- [ ] Add reducer tests for both modes and both Scan/Rescan labels: elevated requests emit `StartScan` immediately; standard requests show the prompt but emit no scan; Standard Scan emits the exact frozen request; Cancel clears the prompt without a scan; unknown privilege status reports an error and does not start. Test that setup confirmation persists consent first and then follows the same prompt flow.
- [ ] On the other device, run `cargo test --lib scan_confirmation`; expect failure until the actions and state exist.
- [ ] Route the first scan, Scan, Rescan, and existing selected-folder rescan through one request function. Resolve All to a snapshot of available roots before showing the popup. For a custom request, align drive/parent filters and reset the page when the scan actually starts; keep the picker-time alignment from Task 2. Disable conflicting actions while a scan, repair, persistence, or relaunch is in progress.
- [ ] Render an egui confirmation window with exactly **Full Scan (Administrator)**, **Standard Scan**, and **Cancel**. Remove the standalone top-bar relaunch button; retain the privilege label in the status area. Closing the confirmation window has Cancel semantics.
- [ ] Add settings operations to save and atomically consume a pending request by token. Encode a version, SID, mode, count, and each length-prefixed `encode_path` value; reject malformed values, non-recursive scopes, invalid paths, wrong token, missing consent, and duplicate consumption. Compare the stored requester SID with both the command-line SID and elevated process SID. Use a single SQLite transaction for validation, deletion, and return of the request. Generate at least 128 random bits with Windows `BCryptGenRandom`, enable `Win32_Security_Cryptography` on `windows-sys`, and fail visibly if generation fails; do not use timestamps or process IDs as tokens.
- [ ] Add index tests: a request round-trips with multiple roots and a Unicode path; wrong token does not consume it; a correct token consumes it once; malformed data and missing consent do not start a scan. Persisting a new request must not overwrite consent, the index, or the user's saved target.
- [ ] Add `admin::current_user_sid() -> io::Result<String>` using `GetTokenInformation(TokenUser)` and Windows SID conversion; compare canonical SIDs, not usernames or display paths. Extend `relaunch_as_admin` to accept the token and requesting SID as individually quoted Windows command-line arguments. Pass no lossy path arguments: the native paths remain in the index handoff.
- [ ] Before resolving or opening the database, parse the internal arguments as `OsString`, compare the current SID against the requester SID, and show a startup error without opening either user's index if they differ. Reject malformed or incomplete internal arguments. Once the same-user database is open, atomically consume and validate the handoff, then start its scan exactly once; an ordinary launch never scans.
- [ ] Persist the handoff before invoking UAC; on cancellation or launch failure, remove that exact pending token, keep the current process open, and report cleanup failure rather than hiding it. On successful process creation, close the original window. The elevated instance must display an error, not substitute a target, if the handoff, consent, database, or privilege validation fails.
- [ ] Ensure the target-filtered page is loaded immediately when the scan starts: `refresh_query_if_needed` currently returns while a job is active, so refresh after filter alignment and before setting `active_job`, then refresh again after the successful commit.
- [ ] On the other device, run `cargo test --lib scan_confirmation`, `cargo test --lib admin`, and `cargo test --test index`. Manually exercise accepted UAC, declined UAC, Standard Scan, popup Cancel, already-elevated start, and credentials for another administrator account. Confirm no scan occurs for the different account. Commit only the task files.

### Task 4: Verified missing-file notice and cleanup

**Files:** Modify `src/repair.rs`, `src/ui.rs`, and `tests/repair.rs`.

**Interfaces:** Extend committed repair outcomes with the original indexed `PathBuf`; the UI shows a dismissible notice and refreshes the query only after a committed parent refresh or subtree removal. Preserve `RepairOutcome::Failed` and `RepairOutcome::Cancelled` for unverified and unsuccessful repairs.

- [ ] Extend `missing_file_with_existing_parent_refreshes_only_direct_active_mode_entries` in `tests/repair.rs` to assert that the committed `ParentRefreshed` outcome carries the missing file path, that the missing file is absent, and that nested and other-mode entries remain. Extend `verified_missing_parent_removes_its_subtree_in_both_modes_only` to assert the missing file path is included in the committed outcome.
- [ ] Add a reducer test that supplies a committed missing-file outcome and asserts a notice containing the file path, `query_dirty == true`, and an idle worker; a failed or cancelled repair must not claim removal or show a confirmed-deletion notice.
- [ ] On the other device, run `cargo test --test repair missing_file_with_existing_parent` and `cargo test --lib missing_file_notice`; expect the new outcome fields and notice test to fail until implemented.
- [ ] Carry `request.path` through the existing verified direct-parent and missing-parent commit branches. Do not infer successful deletion from the first `NotFound` alone: preserve the existing verification and transaction checks. If a parent scan reports the same file again or protects it as unverified, do not claim that it was removed; refresh and report the actual outcome.
- [ ] Add a dismissible egui notice stating that the confirmed file was deleted or does not exist. After a successful cleanup, invalidate the existing query so the list, page count, selection, and page-scoped tree rebuild from SQLite. Preserve and report permission, disconnection, scan, database, and cancellation errors.
- [ ] On the other device, run `cargo test --test repair` and `cargo test --lib missing_file_notice`. Manually delete an indexed file and open it, then repeat with an inaccessible or disconnected location; only verified deletion may remove the entry. Commit only the task files.

### Task 5: Documentation and Windows verification

**Files:** Modify `README.md`; update directly affected `Agent.md` module descriptions if new modules change the map.

**Interfaces:** Consumes the completed target picker, scan confirmation, elevated handoff, and repair notice.

- [ ] Replace obsolete drive-checkbox and standalone administrator-relaunch descriptions in `README.md` with the All/Custom picker, Scan/Rescan confirmation choices, per-user elevated handoff, cancellation, scoped merge, responsive layout, and missing-file notice. Explain that another administrator account cannot automatically continue the original user's scan.
- [ ] On the other device, execute:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

  Expect each command to exit successfully. Fix any failures and rerun the affected check; do not report success based solely on a successful build.
- [ ] On Windows, manually verify first-run consent; Media and Docs; All and custom roots/folders; long paths and narrow windows; popup and UAC cancellation; same-user and different-user elevation; filter/page reset; missing-file repair; inaccessible locations; and scan cancellation preserving the index.
- [ ] Commit the documentation and any verification fixes. Record the actual commands and outcomes in the execution handoff.

## Spec coverage

Tasks 1 and 2 cover target selection, persistence, layout, and scoped merge. Task 3 covers both scan actions, consent, confirmation, UAC, identity, and handoff. Task 4 covers verified deletion, notices, and repair safety. Task 5 covers user documentation and end-to-end Windows checks. Existing integration behavior, including the folder tree, open actions, pagination, and recursive filters, remains covered by the existing tests rather than being reimplemented.
