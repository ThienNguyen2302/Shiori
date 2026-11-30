# File Indexer & Quick Launcher Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a native Windows file indexer and quick launcher that never changes original files.

**Architecture:** A native egui interface queries one per-user SQLite database. A serialized worker scans the active mode into staging, reports progress via a channel, and atomically reconciles verified results while preserving unverifiable paths.

**Tech Stack:** Rust, eframe/egui, jwalk, rusqlite with bundled SQLite, directories, opener, Windows APIs.

## Global Constraints

- The Windows release build must be one `.exe`, with no web frontend or service.
- Store configuration, scan state, and indexes in the OS user data directory, never beside the executable.
- Index metadata only; do not copy, move, modify, or upload indexed files.
- First-run scanning requires explicit local-only consent and selected drives.
- Scan only the active mode; changing to an unscanned mode must not automatically scan.
- Preserve the live index on cancellation and preserve entries under inaccessible or unverified locations.
- A selected-folder rescan is recursive; missing-file repair of an existing parent is non-recursive.
- Missing-folder removal affects both modes only after the parent and its drive are verified.
- Do not follow directory links or reparse points during traversal.
- Follow the approved specification in `docs/superpowers/specs/2026-11-30-file-indexer-design.md`.

---

## File responsibilities and interfaces

- `Cargo.toml`: dependencies and release configuration.
- `src/main.rs`: native entry point and module wiring.
- `src/lib.rs`: exports testable application modules to integration tests.
- `src/config.rs`: user data location, selected drives, consent, and per-mode scan state.
- `src/scanner.rs`: extension classification, traversal, exclusions, cancellation, progress, and scan results.
- `src/index.rs`: SQLite schema, queries, scan reconciliation, and missing-folder removal.
- `src/ui.rs`: application state, queries, filters, progress, consent, actions, and status messages.
- `src/paths.rs`: Windows path-component comparison and drive enumeration.
- `tests/`: filesystem and database integration tests; keep unit tests beside their modules where access to private helpers is useful.

Use the following shared contracts consistently:

```rust
enum Mode { Media, Docs }
enum Category { Image, Video, Document }
struct Entry {
    full_path: std::path::PathBuf,
    file_name: std::ffi::OsString,
    extension: String,
    parent_folder: std::path::PathBuf,
    drive: std::path::PathBuf,
    size_bytes: u64,
    modified_timestamp: i64,
    category: Category,
    mode: Mode,
}
enum ScanScope { Recursive(std::path::PathBuf), Direct(std::path::PathBuf) }
struct ScanRequest { mode: Mode, scopes: Vec<ScanScope> }
struct ScanResult {
    mode: Mode,
    entries: Vec<Entry>,
    verified_directories: Vec<std::path::PathBuf>,
    unverified_paths: Vec<std::path::PathBuf>,
    warnings: Vec<String>,
}
enum ScanEvent {
    Progress { count: u64, directory: std::path::PathBuf },
    Finished(ScanResult),
    Cancelled,
    Failed(String),
}
```

Keep path values lossless: Windows paths can contain non-Unicode UTF-16. Store
the original UTF-16 representation for reopening and a separate display/search
text representation; never reconstruct an actionable path from lossy display
text. Database path identities and containment must respect component
boundaries and Windows case behavior, including case-sensitive directories.
If safe equivalence cannot be established, preserve entries and report it.

## Task 1: Local storage and mode classification

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/config.rs`, `src/scanner.rs`, `src/index.rs`, `src/ui.rs`, `src/paths.rs`

**Interfaces:**
- Produces: `Mode`, `Category`, `Entry`, `classify_extension(&str) -> Option<(Mode, Category)>`, and a config function returning `Result<PathBuf, Error>` for the per-user data directory.

- [ ] Create a Cargo package named `shiori` with `eframe`, `egui`, `jwalk`, `rusqlite` with `bundled`, `directories`, `opener`, and `windows-sys` dependencies. Add `tempfile` as a development dependency. Pin compatible dependency versions in `Cargo.toml` and retain `Cargo.lock`.
- [ ] Write table-driven classification tests covering all extensions from the spec, mixed case, an extension belonging to the other mode, and an unknown extension. For example:

```rust
#[test]
fn classify_extension_recognizes_modes_and_categories() {
    use shiori::scanner::{classify_extension, Category, Mode};

    for extension in ["jpg", "jpeg", "png", "webp", "gif", "bmp", "JpG"] {
        assert_eq!(classify_extension(extension), Some((Mode::Media, Category::Image)));
    }
    for extension in ["mp4", "mkv", "avi", "mov", "webm"] {
        assert_eq!(classify_extension(extension), Some((Mode::Media, Category::Video)));
    }
    for extension in ["pdf", "docx", "doc", "xlsx", "xls", "pptx", "txt", "md"] {
        assert_eq!(classify_extension(extension), Some((Mode::Docs, Category::Document)));
    }
    assert_eq!(classify_extension("unknown"), None);
}
```
- [ ] Run `cargo test classify_extension` and verify the tests fail before implementing classification.
- [ ] Implement the contracts above and classification using ASCII case-insensitive extension matching; initialize the per-user app directory via `directories`. Return a descriptive error if the directory cannot be determined or created.
- [ ] Run `cargo test classify_extension` and `cargo check`. Both must pass.
- [ ] Add a minimal `eframe` application entry point that surfaces initialization errors and builds without requiring an existing database or writing beside the executable.

## Task 2: Transactional index, configuration, and queries

**Files:**
- Modify: `src/index.rs`, `src/config.rs`, `src/paths.rs`
- Create: `tests/index.rs`

**Interfaces:**
- Consumes: `Mode`, `Category`, `Entry`, `ScanResult`.
- Produces: `Index::open(path)`, `Index::query(filter)`, `Index::reconcile(result)`, `Index::remove_missing_subtree(path)`, and persistent selected-drive, consent, and mode-scan-state operations. All operations return explicit errors.

- [ ] Write a test that opens a database in a temporary directory, persists a Media entry and settings, closes it, reopens it, and checks that both the entry and settings survive. Assert that an unscanned Docs mode remains distinguishable from a successfully scanned mode with zero matches.
- [ ] Write query tests for case-insensitive name, extension, and path search; category, drive, parent-folder, and modified month/year filters; and mode isolation. Include enough entries to verify stable pagination without duplicate or omitted rows.
- [ ] Write reconciliation tests with entries under a verified directory, an unverified directory, and a similarly named sibling. Assert only verified entries are replaced. Test rollback by injecting a database failure and checking that the old index survives.
- [ ] Run `cargo test --test index` and verify the new tests fail.
- [ ] Implement SQLite schema creation and versioning, settings, entries, indexed filter fields, and paginated queries. Store timestamps consistently as UTC seconds and group months in local time. Use parameters for all user-supplied query values.
- [ ] Implement transactional reconciliation based on *verified directory membership*, not a raw path string prefix. Unverified files and directories retain old entries; cancellation never calls reconciliation. An empty successful scan still sets the relevant mode's scan state.
- [ ] Implement missing-subtree deletion across both modes using path components, not `LIKE 'prefix%'`. Verify matching drive identity and safe path comparison before deleting; preserve on uncertainty.
- [ ] Run `cargo test --test index`. All persistence, query, transaction, and containment tests must pass.

## Task 3: Background scan and safe partial results

**Files:**
- Modify: `src/scanner.rs`, `src/paths.rs`, `src/index.rs`
- Create: `tests/scanner.rs`

**Interfaces:**
- Consumes: `ScanRequest`, `ScanScope`, `Entry`, `Index::reconcile`.
- Produces: `spawn_scan(request, sender, cancel)` using `std::thread`, `std::sync::mpsc`, and a shared cancellation flag; emits `ScanEvent` values from the shared contracts.

- [ ] Create a temporary tree containing supported files, unsupported files, nested directories, and each excluded directory name, including mixed-case variants. Test that recursive Media and Docs scans return only their own eligible entries and do not enter excluded directories.
- [ ] Add tests showing direct scans include only immediate files, recursive scans include descendants, and directory links or reparse points are not followed. On Windows, use an available reparse-point fixture and explicitly report a skipped test if creating the fixture requires unavailable privileges.
- [ ] Add deterministic tests for cancellation and inaccessible directories using an injectable traversal/error boundary. After cancellation assert the live index is unchanged; after a partial scan assert entries in failed paths remain and a warning is emitted.
- [ ] Run `cargo test --test scanner` and verify the tests fail.
- [ ] Implement jwalk traversal on a worker thread. Count scanned entries, report the current directory and progress without flooding the channel, and check cancellation during traversal and before committing. Capture metadata errors explicitly; record an unverified path instead of manufacturing metadata.
- [ ] Collect directory verification information sufficient to reconcile successful areas without removing entries under skipped, inaccessible, or disconnected areas. Enumerate available drives using Windows APIs; unavailable previously selected drives must remain identifiable as unverified, not as empty scans.
- [ ] Serialize scans and send `Finished`, `Cancelled`, or `Failed`; join or otherwise safely end the worker on shutdown. Commit completed results off the UI thread and surface database errors.
- [ ] Run `cargo test --test scanner` and `cargo test --test index`. All tests must pass.

## Task 4: Missing-file repair and launch actions

**Files:**
- Modify: `src/scanner.rs`, `src/index.rs`, `src/ui.rs`, `src/paths.rs`
- Create: `tests/repair.rs`

**Interfaces:**
- Consumes: index lookup, filesystem metadata, direct-folder scan, subtree deletion.
- Produces: a repair action that returns a user-visible outcome: launched, parent refreshed, subtree removed, or failure with explanation.

- [ ] Test an existing file by injecting a launcher and asserting the original lossless path is passed to it exactly once.
- [ ] Test a missing file whose parent exists: replace stale direct entries with current direct entries for the active mode, keep nested entries and the other mode intact, and report a refresh rather than launching a different file.
- [ ] Test a definitely missing parent on an accessible drive: remove descendants in both modes but preserve an adjacent similarly named sibling. Test inaccessible parent and disconnected drive via injected filesystem errors; both must preserve all entries and return an error.
- [ ] Run `cargo test --test repair` and verify the tests fail.
- [ ] Implement metadata inspection that distinguishes `NotFound` from permission and other errors. Verify the drive separately before deleting a missing parent; do not use `Path::exists()` as a substitute for error classification.
- [ ] Run direct parent repair in the worker and reconcile transactionally. If the parent is definitely missing and the drive is verified, delete its indexed subtree transactionally. On any ambiguous condition retain the index and report the problem.
- [ ] Use `opener::open` for the file and containing folder; propagate launch failures to the UI. Ensure a missing or inaccessible containing folder produces a clear error.
- [ ] Run `cargo test --test repair`, `cargo test --test scanner`, and `cargo test --test index`. All must pass.

## Task 5: Native UI and first-run workflow

**Files:**
- Modify: `src/main.rs`, `src/ui.rs`, `src/config.rs`, `src/index.rs`, `src/scanner.rs`

**Interfaces:**
- Consumes: per-mode scan state, drive enumeration, scan events, paginated queries, repair/launch outcomes.
- Produces: a responsive native application with explicit consent and all specified search, filter, scan, and launch actions.

- [ ] Add tests around a UI-independent application-state reducer: first launch requests consent; accepting selected drives and starting a scan affects only the active mode; switching to an unscanned mode does not start scanning; cancellation and errors produce visible status state.
- [ ] Add state tests for search, filters, pagination, selected-folder rescans, and disabled overlapping-scan actions. Verify repeated progress events do not block access to the prior live results.
- [ ] Run the targeted application-state tests and verify they fail.
- [ ] Implement first-run consent copy stating that indexing stays local, does not upload, and does not move or modify originals. List available drives with explicit selection and a start action; persist consent and selections only after confirmation.
- [ ] Implement Media/Docs switching, search, category/drive/parent/month filters or grouping, paginated or virtualized results, and selection. Use indexed database queries rather than loading every entry into the UI.
- [ ] Add Open File, double-click, Open Folder, Rescan Selected Folder, and Full Rescan. Show count, current directory, cancel, warnings, and failures. Repaint on worker messages without blocking the event loop.
- [ ] Run the targeted application-state tests and `cargo check`. All must pass.

## Task 6: Distribution documentation and verification

**Files:**
- Create: `README.md`
- Modify: `Cargo.toml` only if release verification requires it.

**Interfaces:**
- Consumes: the complete application and approved specification.
- Produces: reproducible build instructions and verified release behavior.

- [ ] Document Windows prerequisites, `cargo build --release`, executable location, per-user storage, supported extensions, exclusions, local-only behavior, scan and cancellation semantics, and how to rescan or repair an index.
- [ ] Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release`. Record any failure and fix it before declaring completion.
- [ ] On Windows, run `target\\release\\shiori.exe` from a directory where the user cannot write beside the executable. Verify first-run consent, drive selection, active-mode scanning, progress/cancel, persistence after restart, both modes, filters, open actions, recursive rescans, and both repair branches.
- [ ] Verify the executable runs without shipping a separate SQLite DLL or web runtime. Confirm no writes occur to indexed files and app data is created under the current user's data directory.
- [ ] Review the final diff and report automated results and any manual checks that could not be performed.

## Self-review

- Coverage: all approved specification sections map to Tasks 1–6.
- Safety: cancellation, partial errors, missing paths, and folder-boundary behavior have dedicated tests.
- Dependencies: the index is implemented before scans consume it; the UI follows tested scan and repair boundaries.
