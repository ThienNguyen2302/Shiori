# RustyFiles and Shiori Integration Design

## Purpose and scope

Integrate selected RustyFiles ideas into Shiori without replacing Shiori's
local metadata indexer, Media and Docs modes, search/filter behavior, scanning
controls, or missing-file repair. The result remains one native Rust desktop
application and executable, with no RustyFiles workspace or unrelated file
manager features in Shiori's build.

The interface will become a structured desktop layout with a page-scoped
folder tree, readable metadata, file actions, and Windows administrator
status and scan-time elevation. Indexing remains explicit and local; the only
automatic scan is the continuation of an explicitly requested elevated scan.
This design adds no directory watchers.

The scan-control and progress requirements in
[`2026-12-09-scan-flow-ux-design.md`](./2026-12-09-scan-flow-ux-design.md)
supersede the scan-control and progress interaction details below where they
differ.

## Integration approach

Three approaches were considered:

1. **Adapt focused patterns into Shiori (selected).** Keep Shiori's scanner,
   SQLite index, and application state. Reuse relevant RustyFiles concepts for
   formatting, a pure folder-tree model, Windows shell actions, and elevation.
   This preserves Shiori's guarantees and avoids importing unrelated
   dependencies.
2. **Replace Shiori indexing with RustyFiles indexing.** This would require
   reconciling its whole-root name index and refresh model with Shiori's
   mode-specific scans, query filters, transactional reconciliation, and
   missing-file repair. It risks losing existing behavior and is not selected.
3. **Import RustyFiles crates or workspace broadly.** This introduces a large
   Windows file-manager dependency/build surface, including unrelated
   subsystems, and is not selected.

RustyFiles' `rf-core/src/entry.rs` provides a useful metadata-model reference,
`rf-core/src/format.rs` demonstrates readable metadata formatting,
`rf-core/src/navtree.rs` separates tree state from UI, and `rf-win/src/shell.rs`
and `rf-win/src/dock/startapps.rs` demonstrate Windows shell and elevation
flows. These are references for focused adaptations, not new workspace
dependencies. RustyFiles' `rf-win/src/listing.rs` lists one directory and its
`rf-win/src/nameindex.rs` implements a different whole-root index; neither
replaces Shiori's recursive `jwalk` scanner and transactional SQLite index.
If implementation code is adapted directly, preserve the applicable MIT
copyright and license notices.

## Data model, index, and folder filter

Shiori's existing `scanner::Entry` remains the canonical indexed item. It
already carries the native full path, file name, extension, parent folder,
drive, size in bytes, Unix modification timestamp, category, and mode. Keep
the native paths as identity; do not substitute display strings or
string-prefix comparisons for path-component-aware comparisons. Convert the
Unix-seconds timestamp explicitly when rendering it; RustyFiles records
milliseconds.

The database remains the source of filtered and paginated results. The
existing parent-folder filter becomes recursive: a selected folder matches
files whose parent is that folder or a descendant folder. This unified
behavior applies both when a tree folder is clicked and when the user chooses
"Use selected result's folder." Combine it with the existing search,
category, drive, and modified-month filters, and compute the result count and
page from the same complete predicate. Folder scope must honor Shiori's
Windows-aware path identity and component boundaries: for example, selecting
`Photos` must not match `Photos-old`. Selecting a folder resets pagination to
the first page. Clearing the parent filter removes this scope.

The UI constructs a temporary folder hierarchy from only the current
`QueryPage.entries`. Add ancestor folder nodes only where a current-page
result requires them; render files as leaves. Expanding or collapsing a node
does not enumerate the disk. Clicking a folder's expand arrow toggles only
its expansion and never changes the folder filter. Clicking its name selects
that folder as the recursive filter and ensures it is expanded; clicking the
name of the already-active folder collapses it without clearing the filter.
Since the tree is rebuilt from the filtered page, all active filters and page
limits bound the displayed hierarchy. Keep expanded state in memory for the
active view. Flat List displays the same page without the hierarchy.

No separate RustyFiles model or database migration is needed. The recursive
parent predicate is the only index-query behavior change; preserve ordering,
count, and pagination semantics.

## Desktop layout and actions

Use the existing egui application:

- A compact top bar shows Shiori and the Media/Docs mode switcher. Show
  administrator status in the status area, not as a standalone relaunch
  button.
- Group search, category, drive, parent-folder, modified-month, and scan
  controls together using egui's `horizontal_wrapped` so they wrap at narrow
  widths. The Scan dropdown directly starts an All scan or opens the custom
  folder picker; **Rescan** directly starts a scan of the current target.
- Give the main area a Folder Tree / Flat List presentation toggle and
  spacious results with readable columns, including human-readable size and
  modified date/time.
- Keep status feedback visible for scan state/progress, result count and page,
  privilege state, launch errors, and UAC outcomes.

Replace the old layout rather than retaining its previous structure alongside
the new one. At narrower window widths, wrap filter and scan controls into
rows, compact or collapse secondary result columns, and make affected
controls and results/tree regions scrollable as needed. Controls and their
actions must remain reachable without clipping or overflowing the window.

Clicking a folder's name selects it as the recursive parent filter and expands
it, reloading the matching results from page one; clicking the active folder
name collapses it without clearing the filter. Clicking the expand arrow only
toggles expansion. The tree and flat list share
the same file selection and actions. Files support Open, Open containing
folder, and Open with…; folder nodes support opening the folder in Explorer.
For a file's Open containing folder action,
launch `explorer.exe /select,"<path>"` so Explorer selects that file in its
parent folder. Use clear labels and status messages for these actions.

Before attempting to open an indexed file, preserve Shiori's existing
verification and missing-file repair. If the file exists, first try its
Windows default handler. Only a definite missing-association error opens the
Windows Open With chooser; identify it by Windows error codes, not localized
error text. Match `ERROR_NO_ASSOCIATION` (1155), the legacy
`SE_ERR_NOASSOC` (31), or `HRESULT_FROM_WIN32(ERROR_NO_ASSOCIATION)` as
applicable to the shell API in use. Other shell errors are reported without a
success-shaped fallback. An explicit Open with… action opens the chooser
directly. Cancelling the chooser is not an error. Use focused Windows shell
APIs and Rusty's shell-action patterns rather than bringing in its full shell
crate; if a chooser cannot be started, report that failure.

## Drive and folder scan selection

Provide a **Scan** dropdown with **All available drives** and **Choose a
folder/drive…**. Selecting All snapshots available drive roots and immediately
requests a scan of those roots in the active mode. Choosing a custom target
opens the native Windows folder picker (`pick_folder`). A successful selection
is validated and persisted, aligns the drive and recursive folder filters,
resets pagination, and immediately requests the custom scan; no separate
Scan/Rescan click follows. Picker cancellation leaves the previous target,
filters, pagination, and status unchanged and is not an error. Report picker,
validation, and persistence failures and do not start a scan on failure.

Provide **Rescan** as a direct action that re-scans the exact current target for
the active mode; it never widens a custom target to All. If that saved target is
invalid, missing, or cannot be verified, report the error and keep unverified
index entries. Keep **Rescan selected folder** beside the selected-result
actions; it recursively scans that result's folder. If the user cancels the
scan confirmation or UAC after selecting a custom target, keep that confirmed
target and its aligned filters.

Custom scans merge into the shared SQLite index. Reconcile confirmed
deletions only within verified portions of the selected target and active
mode; preserve out-of-scope and inaccessible, skipped, disconnected, or
otherwise unverified entries. Previously indexed matching results may be
shown while scanning; refresh after a successful commit.

## Scan-time administrator handling

Detect whether the current process has an elevated administrator token and
show its status in the status area. Apply the same launch flow to Scan and
Rescan in either mode. If detection fails, report the failure rather than
silently assuming a privilege state.

- If elevated, start the requested scan immediately.
- If not elevated, show a confirmation popup with **Full Scan
  (Administrator)**, **Standard Scan**, and **Cancel**. Standard Scan starts
  with current privileges; Cancel closes the popup without starting a scan.
- Full Scan (Administrator) launches the same executable with the Windows
  `runas` verb and a one-shot handoff of the requested mode and exact target.
  For All, the target is the drive-root set resolved for that request.
  Close the original window only after Windows reports that the new process
  started successfully. Treat UAC cancellation as a normal status update and
  keep the original instance open; report other launch failures.

The elevated instance validates the handoff and existing per-user consent,
then automatically starts the requested scan without another confirmation.
Preserve native paths and the requesting user's Windows identity in the
handoff, compare that identity with the elevated process identity, and consume
the request once. If UAC uses a different Windows user account, do not
automatically scan its separate index or access the original user's index;
show an explanation instead. Do not silently substitute a different mode,
target, or database on handoff failure. An ordinary application launch never
starts a scan automatically. Use Shiori's existing `windows-sys` dependency
with only the required feature additions; do not import RustyFiles' Windows
crate.

Every active scan shows a centered progress popup, including standard,
already-elevated, and handoff-resumed scans. Show mode, target/scope, status,
scanned count, current path when available, an animated indeterminate progress
bar, and **Cancel**. Since the scanner has no total, do not imply a percentage.
The popup close control and **Cancel** both request worker cancellation. Keep
the popup visible in a cancelling state until a terminal worker event, then
close it automatically. Preserve terminal status in the status area; cancelled
staged results are never committed.

## Missing-file notice and cleanup

Before opening an indexed file, keep the existing file verification and
parent/drive repair checks. When those checks confirm the file is missing,
show a clear notice that it was deleted or does not exist. Reconcile its
accessible parent or remove the verified missing-parent subtree using the
existing transactional repair rules, then refresh the result list and tree after
the cleanup commits. Do not claim removal succeeded if repair fails or is
cancelled. Permission errors, disconnected drives, and other unverified
paths are not proof of deletion: retain their indexed entries and report the
problem.

## Errors and testing

Keep shell invocation and elevation behind focused, testable boundaries, in
line with Shiori's existing injected filesystem and launcher patterns. Never
hide missing-file, permission, shell, or UAC failures. Do not treat a chooser
cancellation or elevation cancellation as a successful file launch.

Add targeted coverage for:

- Recursive folder queries, including direct files, nested files, case
  handling, similarly prefixed sibling folders, and drive-root scopes such as
  `C:\`; ensure the root matches descendants on `C:` but not paths on `D:`,
  including when path inputs have redundant trailing separators. Ensure
  search, category, drive, and month filters and pagination compose with the
  scope.
- Building and collapsing the page-scoped tree, and selecting a folder to
  reset pagination and reload recursively filtered results; verify the
  expand-arrow toggles only expansion, a non-active folder name selects and
  expands, and the active folder name can collapse without clearing its filter.
- Readable size and modified-time formatting at unit boundaries and valid
  timestamps.
- Default-handler launch, error-code-based missing-association fallback
  (including the applicable Win32/HRESULT forms), explicit Open with,
  Explorer selection of a file in its parent folder, missing files, other
  launch errors, and chooser cancellation.
- Scan and rescan confirmation choices, elevated immediate start, exact
  mode/target handoff and consent checks, different-account rejection, UAC
  cancellation, and launch failures. Verify direct All/Rescan actions and
  immediate custom-picker continuation through the same confirmation flow.
- Custom root and folder selection, picker cancellation and failure, immediate
  scan continuation after persistence, target filtering and pagination reset,
  and preservation of other indexed scopes while confirmed deletions in the
  verified target are reconciled.
- Progress popup visibility for standard, elevated, and handoff-resumed scans;
  cancelling by button and close control; delayed popup closure until terminal
  cancellation; terminal completion/failure closure; and no commit of
  cancelled results.
- Missing-file notice and committed cleanup, including accessible parents,
  verified missing parents, and preservation on unverified paths or failed
  repairs.
- Responsive layout at narrow widths: wrapping controls, accessible collapsed
  columns, and scrolling without clipped or unreachable actions. Manually
  exercise resizing, confirmation-popup spacing, and the native folder picker
  on Windows.

Keep and run Shiori's existing scanner, index, classification, repair, and UI
tests. Update `README.md` to document the new layout, recursive parent-folder
filter behavior, Scan dropdown, custom-picker continuation, direct Rescan
action, progress popup and cancellation behavior, open actions, scan-time
elevation, and missing-file notices.

## Non-goals

- Replacing Shiori's SQLite index or scanner.
- Importing RustyFiles' GPUI application, crates, whole-root index, watcher
  service, previews, archive handling, or general file-management features.
- Starting scans without an explicit user request, enumerating folders solely
  to populate the tree, or changing indexing consent or repair guarantees.
