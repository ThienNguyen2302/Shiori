# RustyFiles and Shiori Integration Design

## Purpose and scope

Integrate selected RustyFiles ideas into Shiori without replacing Shiori's
local metadata indexer, Media and Docs modes, search/filter behavior, scanning
controls, or missing-file repair. The result remains one native Rust desktop
application and executable, with no RustyFiles workspace or unrelated file
manager features in Shiori's build.

The interface will become a structured desktop layout with a page-scoped
folder tree, readable metadata, file actions, and Windows administrator
status and relaunch. Indexing remains explicit and local; this design adds no
automatic scanning or directory watchers.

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

- A compact top bar shows Shiori, the Media/Docs mode switcher, current
  administrator status, and a Relaunch as Administrator action when needed.
- Group search, category, drive, parent-folder, modified-month, and scan
  controls together.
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

Offer quick **All** and **Custom** scan choices. All scans the available drive
roots. Custom uses a native Windows folder picker (`pick_folder` or an Explorer
folder dialog) to choose one drive root or folder as the scan target. Show the
chosen target, preserve its native path, and persist confirmed selection for
subsequent scans. Selecting a drive root also aligns it with that drive's
selection. Cancelling the picker leaves the previous selection and all other
state unchanged and is not an error; report an actual picker failure.

An explicitly started custom scan recursively scans only the chosen target
for the active mode. At scan start, set the active drive filter to the target's
drive and, for a folder, the recursive parent-folder filter to that folder;
for a drive root, clear the parent-folder filter. Reset pagination to page
one. Previously indexed matching results may be shown while the scan runs;
refresh them after a successful commit.

Merge the custom scan into the shared SQLite index. Reconcile confirmed
deletions only within verified portions of the chosen target and active mode;
retain entries outside that target and preserve inaccessible, skipped, or
otherwise unverified entries. Cancellation discards staged scan changes, and
scan or database failures are reported. Existing consent and explicit-scan
requirements still apply. This custom target selection supersedes the
drive-roots-only full-scan selection in the original file-indexer design.

## Administrator handling

At startup, detect whether the current process has an elevated administrator
token and show the result in the top bar. When it is not elevated, the user
may explicitly request relaunch. Start the same executable with Windows'
`runas` verb so UAC handles consent. Close the current window only after
Windows reports that the elevated process was successfully started.

Treat UAC cancellation as a normal, visible status update and keep the current
instance running. Report other launch errors. A normal non-admin launch
continues to work, and elevation does not change the selected scan scope,
indexing-consent rules, or per-user database behavior. Use Shiori's existing
`windows-sys` dependency with only the required feature additions; do not
import RustyFiles' Windows crate.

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
- Administrator detection/relaunch handling, including successful launch,
  UAC cancellation, and other failures where the test environment permits.
- Custom root and folder selection, picker cancellation and failure, immediate
  target filtering and pagination reset, and preservation of other indexed
  scopes while confirmed deletions in the verified target are reconciled.
- Responsive layout at narrow widths: wrapping controls, accessible collapsed
  columns, and scrolling without clipped or unreachable actions. Manually
  exercise resizing and the native folder picker on Windows.

Keep and run Shiori's existing scanner, index, classification, repair, and UI
tests. Update `README.md` to document the new layout, recursive parent-folder
filter behavior, scan target choices and picker, open actions, and
administrator relaunch.

## Non-goals

- Replacing Shiori's SQLite index or scanner.
- Importing RustyFiles' GPUI application, crates, whole-root index, watcher
  service, previews, archive handling, or general file-management features.
- Indexing automatically, enumerating folders solely to populate the tree, or
  changing indexing consent or repair guarantees.
