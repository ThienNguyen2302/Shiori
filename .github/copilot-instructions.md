# Shiori Copilot Instructions

## Project summary

Shiori is a Windows-native Rust desktop file indexer and quick launcher. It uses
`eframe`/`egui` for the UI, `jwalk` for filesystem traversal, bundled
`rusqlite` for the local SQLite index, `directories` for per-user app storage,
and `opener` for launching files and folders.

The application only indexes file metadata. It does not copy, move, modify,
upload, or delete original files.

## Build, format, lint, and test

Use Cargo at the repository root:

- `cargo build`
- `cargo build --release`
- `cargo test`
- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`

Run focused tests:

- All classification tests: `cargo test classify_extension`
- Integration test binaries: `cargo test --test index`,
  `cargo test --test scanner`, or `cargo test --test repair`
- One exact test name: `cargo test <test_name>`
- Combine one integration test with an exact name:
  `cargo test --test scanner recursive_scans_return_only_their_mode_and_skip_excluded_directories`

Add or update tests beside the behavior they cover. Integration tests live in
`tests/index.rs`, `tests/scanner.rs`, `tests/repair.rs`, and
`tests/classification.rs`.

## Architecture

- `src/main.rs` creates the native `eframe` application and passes startup
  database state into `App`.
- `src/lib.rs` exposes the modules used by integration tests and the binary.
- `src/config.rs` owns per-user app-data and database paths.
- `src/index.rs` owns SQLite schema initialization, settings, mode scan state,
  paginated/filterable queries, transactional reconciliation, and missing
  subtree removal.
- `src/scanner.rs` classifies extensions and runs serialized background scans.
  Worker events flow through `std::sync::mpsc` as progress, finished, cancelled,
  or failed.
- `src/paths.rs` provides lossless Windows path encoding, component-aware
  comparison, normalized path identity keys, drive roots, and drive discovery.
- `src/repair.rs` handles open-file and open-folder actions, distinguishes
  missing from inaccessible filesystem state, refreshes direct parent entries,
  or removes a verified missing subtree.
- `src/ui.rs` contains the egui application state and native UI. It consumes
  database pages and worker events instead of loading the complete index.

The live SQLite index is in the OS local app-data directory, with the database
named `index.sqlite3`. Do not write index/configuration state beside the
executable.

## Repository invariants

- `Mode::Media` covers images and videos; `Mode::Docs` covers documents.
- Extension matching is ASCII case-insensitive.
- Only the active mode is scanned. Switching modes must not start a scan.
- Full rescans are recursive. Rescan Selected Folder is recursive.
  Missing-file repair rescans an existing parent non-recursively.
- Cancellation discards staged scan results and leaves the live index unchanged.
- Reconcile only verified directories. Preserve entries in inaccessible,
  disconnected, skipped, or otherwise unverified locations.
- An empty successful scan is distinct from an unscanned mode: an empty scan
  records completion only when at least one directory was verified.
- Missing-file repair must distinguish `NotFound` from permission and other
  filesystem errors. Never use `Path::exists()` as an unqualified substitute.
- Missing-parent removal is allowed across both modes only after parent and
  drive verification; ambiguous paths preserve indexed entries.
- Do not follow directory links or Windows reparse points during traversal.
- Never use lossy display text or a raw string prefix for path identity,
  containment, reconciliation, or subtree deletion. Use `src/paths.rs` helpers
  and component/path relations.
- Preserve UTF-16 actionable paths on Windows. Search/display text may be
  separate, but it must not replace the original path used to launch files.
- Exclude `Windows`, `Program Files`, `Program Files (x86)`, `AppData`,
  `$RECYCLE.BIN`, `System Volume Information`, `.git`, and `node_modules`,
  matched case-insensitively.

## Concurrency and persistence conventions

- Scans use a shared cancellation flag and are serialized by the scan gate.
- The worker stage is separate from the live index. Commit finished results
  through `Index::reconcile` in a transaction.
- Database operations and parent repair operations must remain transactional.
- The UI receives bounded progress events through `mpsc` and repaints rather
  than blocking on traversal or SQLite work.
- Query by mode and filters in SQLite; paginate with `QueryFilter` rather than
  loading all entries into egui state.

## First-run behavior

The UI requires explicit consent before its initial scan. Consent copy must state
that indexing stays local, originals are not moved/modified/copied/uploaded,
and selected drives are persisted only after confirmation.

