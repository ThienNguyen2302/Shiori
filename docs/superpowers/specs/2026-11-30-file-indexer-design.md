# File Indexer & Quick Launcher Design

## Purpose and scope

Build a Windows desktop application in Rust that indexes file metadata locally
and launches files in their default applications. The app does not copy, move,
modify, or upload indexed files. It has no internal file viewers, web frontend,
backend service, or telemetry. A release build produces a single executable;
SQLite is bundled so users do not need a separate SQLite installation.

The project uses `eframe`/`egui` for the interface, `jwalk` for traversal,
`rusqlite` for storage, `directories` for per-user app data, and `opener` for
launching files and folders.

## Modes and indexed data

- Media: images (`jpg`, `jpeg`, `png`, `webp`, `gif`, `bmp`) and videos
  (`mp4`, `mkv`, `avi`, `mov`, `webm`).
- Docs: documents (`pdf`, `docx`, `doc`, `xlsx`, `xls`, `pptx`, `txt`, `md`).

Extension matching is case-insensitive. Each indexed entry records its full
path, file name, extension, parent folder, drive, size, modification timestamp,
category, and mode. Files whose required metadata cannot be read are reported
as scan errors rather than assigned fabricated values.

One SQLite database stores entries for both modes, settings, and per-mode scan
state under the OS user data directory. Indexes and database queries support
search and filtering without loading the complete index into the UI. A launch
opens existing data immediately and never starts a scan automatically.

## Consent and scan selection

Before any initial scan, show a setup screen explaining local-only indexing,
that originals are not moved or modified, and that no files are uploaded. Let
the user select available drive roots and explicitly start scanning the
currently selected mode. Persist the selection for subsequent scans and allow
it to be changed.

A mode that has not been scanned shows an empty state with an explicit scan
action. Full rescan scans the selected drives for the active mode only.
Rescan Selected Folder scans the chosen folder and its descendants for the
active mode. Automatic missing-file repair of an existing parent scans only
files directly in that parent.

By default, skip directories named `Windows`, `Program Files`,
`Program Files (x86)`, `AppData`, `$RECYCLE.BIN`,
`System Volume Information`, `.git`, and `node_modules`, using
case-insensitive name matching. Do not follow directory links or reparse
points during traversal, avoiding cycles and unexpected excursions beyond the
selected scope.

## Scanning, persistence, and errors

Run traversal on a background thread, communicating progress, completion,
cancellation, and errors to the UI through `std::sync::mpsc`. Show the scanned
count and current directory, provide cancellation, and keep the interface
responsive. Scans are serialized so overlapping updates cannot overwrite one
another; the UI explains when a scan is already running.

Stage scan results separately from the live index. Cancellation discards staged
results and leaves the previous index unchanged. On completion, replace
entries for successfully examined portions of the active mode in a
transaction. Preserve previous entries in unreadable or otherwise unverified
directories and for files whose metadata could not be read; report warnings.
An inaccessible or disconnected drive is not evidence that its files were
deleted and its previous entries must be preserved. Database or scan failures
are surfaced to the user rather than reported as success.
An empty scan records completion only if at least one directory was verified;
an entirely unverified scan retains the previous mode scan state. Paths with
parent components are treated as ambiguous for reconciliation and subtree
removal, preserving affected entries and reporting the ambiguity.

## Interface and actions

Provide a mode switcher and a search field matching name, extension, or path.
Offer category (All, Images, Videos, Docs, as appropriate to the active mode),
drive, parent folder, and modified month/year filters or groupings. Results
display enough metadata to distinguish similarly named files. Searching and
displaying tens of thousands of entries must remain responsive.

Users can open a file by action or double-click, open its containing folder,
rescan a selected folder, or run a full rescan. Use the OS default applications
via `opener`; report launch errors clearly.

## Missing-file self-healing

Before opening a file, inspect its path using an operation that distinguishes
not-found from permission and other errors. On success, launch it. On a
definite missing-file result:

1. Inspect the indexed parent and its drive. If the parent exists and is
   accessible, rescan that parent non-recursively for the active mode,
   transactionally update its direct entries, and report the repair.
2. If the drive is accessible and the parent is definitively missing, remove
   indexed entries for that folder and its descendants across modes in a
   transaction, then notify the user.
3. If the drive or parent cannot be verified because of permissions,
   disconnection, or another error, retain existing entries and explain the
   problem.

Path containment must use Windows-aware path component boundaries, not a raw
string prefix, so removing one folder cannot remove a similarly named sibling.
Any repair scan follows the same cancellation, error, and preservation rules
as other scans.

## Project layout and verification

Use `Cargo.toml` and focused modules `src/main.rs`, `src/config.rs`,
`src/scanner.rs`, `src/index.rs`, and `src/ui.rs`; add a small supporting
module only if needed for a clear boundary. Keep configuration and database
files in the user data directory, not beside the executable.

Automated tests cover extension classification, skipped directories, persisted
state and indexed queries, active-mode isolation, recursive versus
non-recursive scans, canceled scans, inaccessible locations, and both
missing-file repair branches including sibling-folder boundary cases. Verify a
Windows release build and manually exercise first-run consent, switching modes,
opening files/folders, progress, cancellation, and rescans.
