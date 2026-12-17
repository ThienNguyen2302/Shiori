# Scan Flow UX Revision Design

> **Revision (2026-12-14):** The scan toolbar now has one `Scan ▾` dropdown.
> `Rescan current target` appears first for custom targets, followed by
> `All available drives` and `Choose a folder/drive…`. The standalone Rescan
> button and any statement that Rescan remains immediately beside Scan are
> superseded by [Prototype Visual Alignment](./2026-12-14-prototype-visual-alignment-design.md).

## Status and relationship to the integration design

This revision refines the scan controls, scan lifecycle feedback, and responsive
layout in
[`2026-12-04-rustyfiles-shiori-integration-design.md`](./2026-12-04-rustyfiles-shiori-integration-design.md).
It is normative for scan-flow behavior where the documents differ. All other
index, tree, file-opening, elevation, consent, and missing-file guarantees in
the integration design remain in force. The Drive-rooted Folder Tree
(merging, ancestor anchoring, and auto-expansion) is specified separately in
[`2026-12-13-drive-rooted-folder-tree-design.md`](./2026-12-13-drive-rooted-folder-tree-design.md).

## Goals

- Start an All or custom scan through one direct action, without a follow-up
  Scan/Rescan click after choosing a custom target.
- Keep Rescan immediately available for the current target and active mode.
- Show a cancellable progress popup for every active scan, including scans
  started after elevation or resumed through the one-shot handoff.
- Keep the controls reachable and aligned at ordinary and narrow window sizes.
- Preserve the shared SQLite index, verified-scope reconciliation, same-user
  elevation, and missing-file repair behavior.

## Scan controls and request flow

The scan control is a **Scan** dropdown with:

- **All available drives**: snapshot available drive roots when selected, then
  immediately request a scan of those roots for the active mode.
- **Choose a folder/drive…**: open the native Windows folder picker. On a
  successful selection, validate and persist the exact native target, align
  the drive and recursive folder filters, reset pagination, and immediately
  request that target's scan. Do not require another Scan or Rescan click.

Picker cancellation is a no-op: retain the previous target, filters,
pagination, and status, and show no error. Picker, validation, or persistence
failures are reported and must not start a scan. A confirmed custom target
remains selected if the user later cancels the scan confirmation or UAC flow.

**Rescan** immediately scans the exact current target for the active mode; it
never widens a custom target to All. If that saved custom target is invalid,
missing, or cannot be verified, Shiori reports the error and starts no scan. A
scan that verifies no directories keeps all existing index entries. The
selected-result **Rescan selected folder** action remains available next to
result actions and requests a recursive scan of that folder. Each request uses
the existing consent and privilege checks. A standard process shows the
existing confirmation with exactly **Full Scan (Administrator)**,
**Standard Scan**, and **Cancel**; an already-elevated process starts directly.
Closing that confirmation is equivalent to Cancel.

Custom scans merge into the shared SQLite index. Reconcile confirmed deletions
only in verified portions of the requested target and active mode; retain
other scopes and all inaccessible, skipped, disconnected, or otherwise
unverified entries. Reset pagination and align the filters to a custom target
when that target is accepted, before presenting any scan confirmation.

## Scan progress and cancellation

While a scan worker is active, show a centered progress popup for standard
scans, already-elevated scans, and elevated scans resumed through handoff. The
popup shows the active mode, requested target/scope, status, scanned count,
and current path when available. It includes a visually animated,
indeterminate progress bar because the scanner does not report a total, and a
**Cancel** button.

Clicking **Cancel** or the popup close control requests cancellation through
the existing worker cancellation flag. The popup remains visible in a
cancelling state, with duplicate cancellation disabled, until the worker
reports a terminal event. Cancellation discards staged results and leaves the
live index unchanged. The popup closes automatically only after successful
completion, confirmed cancellation, or failure. Terminal failure/cancellation
feedback remains visible in the status area after the popup closes.

The popup is tied to the scan worker lifecycle, not to the elevation request:
it appears as soon as a scan becomes active and is also shown by the elevated
instance after a valid handoff. A failed or declined elevation does not create
a scan popup because no scan worker started.

## Layout and confirmation popup

Keep the filter and scan controls in a `horizontal_wrapped` group within a
vertically scrollable control region. The dropdown, target label, and Rescan
action must not create an isolated, awkwardly wrapped action row. Keep
**Rescan selected folder** with the selected-result actions. At narrow widths,
controls and secondary result columns may wrap, compact, collapse, or scroll,
but no action may be clipped or overlap another control.

Give the scan confirmation popup comfortable internal spacing and a clear,
consistent button layout for its three choices. Preserve the existing
responsive result scrolling and the status area.

The result action toolbar (**Open**, **Open with…**, **Open containing
folder**, **Rescan selected folder**) wraps onto additional rows or scrolls
horizontally at narrow widths. No button label is clipped.

The **Type** filter options depend on the active top-level mode and match the
categories the scanner indexes:

- **Media**: **All**, **Image**, **Video**.
- **Docs**: **All**, **Document**.

The prototype's **Audio** and **Archive** options have no backing category in
the scanner, so they are not offered. Adding them would require scanner and
index changes outside this revision.

## Preserved safety and repair rules

- Elevation remains an explicit, one-shot `runas` handoff carrying the exact
  mode and native scan scopes. The elevated process requires the requester's
  same Windows user identity and saved consent before scanning. Do not continue
  under a different Windows account, add a top-bar Relaunch button, or start a
  scan on an ordinary application launch.
- Keep scan results staged until successful completion and commit them through
  the existing transactional reconciliation. Cancellation, worker failure,
  and database failure must not report a successful scan or commit partial
  results.
- Keep the missing-file popup and verified repair behavior: refresh direct
  parent entries for an accessible parent; remove a subtree from both modes
  only after the parent and drive are verified missing; preserve entries when
  the location is inaccessible or ambiguous. Never delete original files.

## Verification and documentation

Add focused UI/state tests for the dropdown choices, immediate custom-picker
continuation, picker cancellation/failure, custom filter and page alignment,
standard/elevated/handoff starts, progress popup terminal/cancellation
behavior, and mode-dependent Type options. In particular, verify that closing the popup requests cancellation
but does not hide it before the worker's terminal event, and that cancelled
results are not committed. Keep the existing index, scanner, repair, and UI
tests.

Update the integration design and README to describe the dropdown, direct
custom-scan continuation, direct Rescan action, progress popup and delayed
close during cancellation, mode-dependent Type options, responsive control placement, elevation behavior,
and preserved missing-file notice.

Manual verification on Windows:

- Picker cancellation leaves the target, filters, page, and status unchanged.
- At normal and narrow widths, long labels truncate with a full-path tooltip,
  the result toolbar wraps or scrolls without clipping, and Scan, Rescan, and
  filters stay reachable.
- Standard and elevated scans, UAC cancellation, and scan cancellation behave
  as described above.
