# RustyFiles and Shiori Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Integrate a page-scoped folder tree, readable metadata, smart Windows file opening, and administrator relaunch into Shiori while preserving its existing indexing and repair behavior.

**Architecture:** Keep Shiori's SQLite index, scanner, modes, and application state. Extend the existing recursive parent filter with a component-safe indexed path range, derive a temporary tree from the current `QueryPage`, and add focused Windows shell/elevation adapters behind Shiori's existing launcher and UI-state boundaries.

**Tech Stack:** Rust 2021, eframe/egui 0.31, rusqlite 0.34 with bundled SQLite, existing `windows-sys` 0.59, and standard-library process/path APIs.

## Global Constraints

- The result remains one native Rust desktop application and executable, with no RustyFiles workspace or unrelated file manager features in Shiori's build.
- Indexing remains explicit and local; this design adds no automatic scanning or directory watchers.
- Shiori's existing `scanner::Entry` remains the canonical indexed item.
- Folder scope must honor Shiori's Windows-aware path identity and component boundaries: for example, selecting `Photos` must not match `Photos-old`.
- No separate RustyFiles model or database migration is needed. The recursive parent predicate is the only index-query behavior change.
- A normal non-admin launch continues to work, and elevation does not change the selected roots, indexing-consent rules, or per-user database behavior.
- If implementation code is adapted directly, preserve the applicable MIT copyright and license notices.
- Do not add a date/time or Windows API crate; extend the existing `windows-sys` dependency only with the Win32 features required by this plan.

---

## File responsibilities and interfaces

- `src/paths.rs`: lossless path encoding, Windows-aware path comparison, and the new binary path-key prefix range helper.
- `src/index.rs`: SQLite query predicates, counts, ordering, and pagination. `QueryFilter.parent_folder` keeps its existing type and becomes recursive.
- `tests/index.rs`: database integration tests for recursive parent filtering and composition with current filters and pages.
- `src/folder_tree.rs`: pure, disk-independent tree construction from the current page; owns no scanning or persistent state.
- `src/format.rs`: size formatting and checked local-time rendering from Unix seconds.
- `src/repair.rs`: repair request/action types, injectable launcher interface, Windows default-open fallback, Open With, folder opening, and Explorer file selection.
- `src/admin.rs`: Win32 token-elevation detection and user-requested `runas` relaunch.
- `src/ui.rs`: application reducer, view state, toolbar, folder-tree/flat-list rendering, launch actions, and visible operation status.
- `src/main.rs`: initialize the application with the detected administrator status.
- `src/lib.rs`: export the new `folder_tree`, `format`, and `admin` modules for the UI and tests.
- `Cargo.toml`: add only needed `windows-sys` features; keep the existing dependency set.
- `README.md` and `Agent.md`: explain the user-visible behavior and keep the module map accurate.

Shared interfaces introduced by the plan:

```rust
// src/paths.rs
pub fn path_key_prefix_range(path: &Path) -> (Vec<u8>, Vec<u8>);

// src/folder_tree.rs
pub struct FolderTreeNode {
    pub path: PathBuf,
    pub name: OsString,
    pub folders: Vec<FolderTreeNode>,
    pub files: Vec<Entry>,
}
pub fn build_folder_tree(entries: &[Entry]) -> Vec<FolderTreeNode>;

// src/format.rs
pub fn format_size(bytes: u64) -> String;
pub fn format_modified(unix_seconds: i64) -> io::Result<String>;

// src/admin.rs
pub fn is_elevated() -> io::Result<bool>;
pub fn relaunch_as_admin() -> io::Result<()>;
pub fn is_uac_cancelled(error: &io::Error) -> bool;

// src/repair.rs
fn system_shell_open(path: &Path) -> io::Result<()>;
fn is_missing_association(code: i32) -> bool;
fn start_open_with_dialog(path: &Path) -> io::Result<()>;
pub trait RepairLauncher: Send + Sync {
    fn open(&self, path: &Path) -> io::Result<()>;
    fn open_with(&self, path: &Path) -> io::Result<()>;
    fn select_in_explorer(&self, file_path: &Path) -> io::Result<()>;
}
```

`path_key_prefix_range` returns a lower-inclusive and upper-exclusive key
range. `build_folder_tree` receives only one page of filtered entries; its
folder nodes are synthetic ancestors, not a disk listing. `format_modified`
returns an error when the timestamp cannot be represented or converted; the
UI must show that failure rather than a fabricated date.

## Task 1: Recursive, component-safe parent filtering

**Files:**
- Modify: `src/paths.rs`, `src/index.rs`
- Test: unit tests in `src/paths.rs`, integration tests in `tests/index.rs`

**Interfaces:**
- Consumes: `path_key(&Path) -> Vec<u8>`, `QueryFilter.parent_folder: Option<PathBuf>`.
- Produces: `path_key_prefix_range(&Path) -> (Vec<u8>, Vec<u8>)`; `Index::query` matches direct files and all descendant files under the selected folder while retaining its current count/order/page contract.

- [ ] Add a `src/paths.rs` test helper that checks whether a candidate key is inside a root's lower-inclusive/upper-exclusive range. Add cases for a direct child, a nested child, `Photos-old`, another drive, a drive root `C:\`, and equivalent paths with redundant trailing separators.

```rust
use super::{path_key, path_key_prefix_range};
use std::path::Path;

fn in_path_range(root: &str, candidate: &str) -> bool {
    let (lower, upper) = path_key_prefix_range(Path::new(root));
    let key = path_key(Path::new(candidate));
    lower <= key && key < upper
}

#[cfg(windows)]
#[test]
fn path_key_prefix_range_respects_components_and_drive_roots() {
    assert!(in_path_range(r"C:\Photos", r"C:\Photos\one.jpg"));
    assert!(in_path_range(r"C:\Photos", r"C:\Photos\Nested\two.jpg"));
    assert!(!in_path_range(r"C:\Photos", r"C:\Photos-old\three.jpg"));
    assert!(in_path_range(r"C:\", r"C:\Photos\one.jpg"));
    assert!(!in_path_range(r"C:\", r"D:\Photos\one.jpg"));
    assert_eq!(
        path_key_prefix_range(Path::new(r"C:\Photos\")),
        path_key_prefix_range(Path::new(r"C:\Photos\\"))
    );
}
```

- [ ] Add an index integration test using the existing `entry(path, mode, category, timestamp)` and `scanned(mode, entries, verified)` helpers. Seed a file directly under `Photos`, one under `Photos\Nested`, and one under `Photos-old`; query with `parent_folder = Photos` and assert the first two match while the sibling does not.
- [ ] Extend the integration test to combine recursive parent scope with search, category, drive, modified month, `limit`, and `offset`. Assert every page reports the same total and contains no duplicate or omitted in-scope paths.
- [ ] Run `cargo test --lib path_key_prefix_range` and `cargo test --test index`; verify the new tests fail because the helper is not implemented and the query is still exact-parent-only.
- [ ] Implement `path_key_prefix_range` by taking the existing `path_key` bytes, finding the last byte below `0xFF`, incrementing it, and truncating after that byte for the exclusive upper bound. The key begins with a platform tag, so a valid path always has an upper bound.

```rust
pub fn path_key_prefix_range(path: &Path) -> (Vec<u8>, Vec<u8>) {
    let lower = path_key(path);
    let mut upper = lower.clone();
    let last = upper
        .iter()
        .rposition(|byte| *byte != u8::MAX)
        .expect("path keys begin with a platform tag");
    upper[last] += 1;
    upper.truncate(last + 1);
    (lower, upper)
}
```

- [ ] Import `path_key_prefix_range` in `src/index.rs`. Replace the exact `parent_path = ?` predicate with `path_key >= ? AND path_key < ?`. Bind both BLOB bounds after the existing mode equality so the `(mode, path_key)` primary key supports the range scan and existing `ORDER BY path_key` remains stable. Use this same predicate for both count and page queries.

```rust
if let Some(parent) = filter.parent_folder.as_deref() {
    let (lower, upper) = path_key_prefix_range(parent);
    clauses.push("path_key >= ? AND path_key < ?".to_owned());
    values.push(Value::Blob(lower));
    values.push(Value::Blob(upper));
}
```

- [ ] Run `cargo test --lib path_key_prefix_range` and `cargo test --test index`; require all existing and new tests to pass.
- [ ] Commit as `feat: make parent folder filtering recursive`.

## Task 2: Page-derived folder tree model

**Files:**
- Create: `src/folder_tree.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `&[scanner::Entry]` from the active `QueryPage`.
- Produces: `FolderTreeNode` and `build_folder_tree(&[Entry]) -> Vec<FolderTreeNode>`.

- [ ] Add pure unit tests for a page with two files in one folder, a file in a nested folder, and a file on another drive. Assert shared ancestors are represented once, files are leaves under their immediate parent, and every input page entry appears exactly once.
- [ ] Add a test with a page containing only one nested file and assert no unrelated sibling folder is created. The builder must not call `read_dir`, `WalkDir`, or any scanner.

```rust
use crate::paths::drive_root;
use crate::scanner::{Category, Entry, Mode};
use std::path::PathBuf;

fn entry(path: &str) -> Entry {
    let full_path = PathBuf::from(path);
    Entry {
        file_name: full_path.file_name().unwrap().to_os_string(),
        extension: full_path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        parent_folder: full_path.parent().unwrap().to_path_buf(),
        drive: drive_root(&full_path),
        size_bytes: 0,
        modified_timestamp: 0,
        category: Category::Image,
        mode: Mode::Media,
        full_path,
    }
}

#[cfg(windows)]
#[test]
fn tree_contains_only_ancestors_and_files_from_the_given_page() {
    let tree = build_folder_tree(&[
        entry(r"C:\Photos\one.jpg"),
        entry(r"C:\Photos\two.jpg"),
        entry(r"C:\Photos\Trips\three.jpg"),
        entry(r"D:\Docs\four.jpg"),
    ]);

    let photos = &tree[0].folders[0];
    assert_eq!(photos.path, PathBuf::from(r"C:\Photos"));
    assert_eq!(photos.files.len(), 2);
    assert_eq!(photos.folders.len(), 1);
    assert_eq!(photos.folders[0].files.len(), 1);
    assert_eq!(tree[0].path, PathBuf::from(r"C:\"));
    assert_eq!(tree[1].path, PathBuf::from(r"D:\"));
    assert_eq!(tree[1].folders[0].files.len(), 1);
}
```

- [ ] Run `cargo test --lib folder_tree`; verify it fails before the module exists.
- [ ] Implement `FolderTreeNode { path, name, folders, files }` and `build_folder_tree`. Build only ancestors needed by the supplied entries, beginning at each entry's drive root. Use `path_key` to identify/reuse a node so Windows ASCII-case variants do not duplicate it; preserve original `PathBuf` and `OsString` values for display and actions.

```rust
#[derive(Clone, Debug)]
pub struct FolderTreeNode {
    pub path: PathBuf,
    pub name: OsString,
    pub folders: Vec<FolderTreeNode>,
    pub files: Vec<Entry>,
}
```

- [ ] Keep the model's iteration deterministic: preserve the query's path-key order for files and sort folder siblings by `path_key`.
- [ ] Export `pub mod folder_tree;` from `src/lib.rs`; do not store the tree in SQLite.
- [ ] Run `cargo test --lib folder_tree`; require all tree-model tests to pass.
- [ ] Commit as `feat: build folder tree from indexed page`.

## Task 3: Readable size and modified-time formatting

**Files:**
- Create: `src/format.rs`
- Modify: `src/lib.rs`, `Cargo.toml`

**Interfaces:**
- Produces: `format_size(u64) -> String` and `format_modified(i64) -> io::Result<String>`.

- [ ] Add unit tests for byte values below 1 KiB and exact 1 KiB, 1 MiB, and 1 GiB boundaries, plus a fractional value such as 1536 bytes.
- [ ] Add a modified-time test using a valid mid-year Unix timestamp. Assert the displayed local value contains a four-digit year, date/time separator, and time; use a timestamp well away from a year boundary so the test is independent of the machine's time zone.
- [ ] Add Windows-gated tests that a valid timestamp formats locally and an unrepresentable timestamp returns an error instead of a default or fabricated date. On non-Windows, assert `format_modified` returns `io::ErrorKind::Unsupported`.
- [ ] Run `cargo test --lib format`; verify the tests fail before implementing the module.

```rust
assert_eq!(format_size(1023), "1023 B");
assert_eq!(format_size(1024), "1.0 KB");
assert_eq!(format_size(1536), "1.5 KB");
assert_eq!(format_size(1024 * 1024), "1.0 MB");
assert_eq!(format_size(1024 * 1024 * 1024), "1.0 GB");
```

- [ ] Implement size output with 1024-based units and readable `B`, `KB`, `MB`, and `GB` labels (one decimal place for scaled values).
- [ ] On Windows, convert Unix seconds to `FILETIME`, use `FileTimeToLocalFileTime` and `FileTimeToSystemTime`, and format `SYSTEMTIME` as `YYYY-MM-DD HH:MM`. Convert failed Win32 calls and out-of-range values into `io::Error`; do not fall back silently. Add `Win32_System_Time` to the existing `windows-sys` feature list. Keep the module available on other targets for compilation, but return an explicit `io::ErrorKind::Unsupported` from non-Windows `format_modified`; gate native timestamp tests with `#[cfg(windows)]`.

```rust
pub fn format_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let (value, unit) = if bytes < 1024 * 1024 {
        (bytes as f64 / KIB, "KB")
    } else if bytes < 1024 * 1024 * 1024 {
        (bytes as f64 / KIB.powi(2), "MB")
    } else {
        (bytes as f64 / KIB.powi(3), "GB")
    };
    format!("{value:.1} {unit}")
}
```

- [ ] Export `pub mod format;` from `src/lib.rs`.
- [ ] Run `cargo test --lib format` and `cargo check`; require the formatting and Windows API calls to compile and tests to pass.
- [ ] Commit as `feat: format indexed file metadata`.

## Task 4: Smart opening and Explorer selection

**Files:**
- Modify: `src/repair.rs`, `tests/repair.rs`, `Cargo.toml`

**Interfaces:**
- Consumes: `RepairRequest`, `RepairAction`, `RepairDependencies`, and the verified indexed `Entry`.
- Produces: `RepairAction::OpenWith`, `RepairAction::OpenFolder`, matching request constructors, and `RepairLauncher::{open, open_with, select_in_explorer}`.

- [ ] Extend the recording launcher in `tests/repair.rs` with separate call logs for default open, Open With, and Explorer selection. Add tests asserting the existing Open File path is verified and sent once to the default launcher; explicit Open With verifies the indexed file then sends its original path to `open_with`; Open containing folder verifies its parent but passes the original file path to `select_in_explorer`.
- [ ] Add tests for a missing indexed file using Open With: retain Shiori's existing parent-refresh/missing-file repair behavior and do not show the chooser for a file that cannot be found.
- [ ] Add tests for the folder-tree `OpenFolder` request: an existing directory is passed to the default folder launcher; a missing path, file path, or metadata error returns a failure without launching.
- [ ] Add a unit test for an error-code classifier: return true only for `SE_ERR_NOASSOC` (31), `ERROR_NO_ASSOCIATION` (1155), and `HRESULT_FROM_WIN32(ERROR_NO_ASSOCIATION)`; return false for file-not-found, access-denied, and arbitrary launch errors.
- [ ] Run `cargo test --test repair` and `cargo test --lib repair`; verify the new tests fail before changing the launcher interface.
- [ ] Add `RepairAction::OpenWith` and `RepairAction::OpenFolder`, and constructors `RepairRequest::open_with` and `RepairRequest::open_folder`. Keep file actions passing through `open_indexed_entry` and metadata verification; handle `OpenFolder` by validating that the requested path exists as a directory before invoking the launcher.
- [ ] Extend `RepairLauncher` with `open_with` and `select_in_explorer`; update `RepairDependencies::system()` and all test launchers.
- [ ] On Windows, implement default open through `ShellExecuteW` and inspect numeric Win32/Shell return codes. Only the explicit no-association codes trigger `open_with`; surface every other failure. For explicit Open With and the no-association fallback, start `rundll32.exe shell32.dll,OpenAs_RunDLL <path>` using `Command` arguments, not a manually concatenated command string. Report that the chooser was started, not that the file itself was opened.
- [ ] Add `Win32_UI_Shell` to the existing `windows-sys` features for `ShellExecuteW`. Convert ShellExecute's `HINSTANCE` results at or below 32 into errors that preserve the numeric code; also inspect the documented Win32/HRESULT error codes without parsing localized messages.

```rust
match system_shell_open(path) {
    Ok(()) => Ok(()),
    Err(error) if error.raw_os_error().is_some_and(is_missing_association) => {
        start_open_with_dialog(path)
    }
    Err(error) => Err(error),
}
```

- [ ] Implement `select_in_explorer` with `explorer.exe /select,"<file path>"`. Build the argument from `OsString` parts so the indexed path is not reconstructed from lossy display text. Keep a non-Windows test implementation behind `cfg` if needed for `cargo test`.
- [ ] Ensure a chooser launch failure and all non-association shell errors become `RepairOutcome::Failed`; chooser cancellation is simply the user closing the separately started dialog and is not reported as an error or as a completed file open.
- [ ] Update `RepairOutcome` display and `ApplicationState::handle_repair_outcome` so an `OpenWith` outcome says the chooser started, not that a file opened; keep default-open and Explorer-selection success messages distinct.
- [ ] Run `cargo test --test repair`, `cargo test --test index`, and `cargo check`; require existing repair branches and new opening behavior to pass.
- [ ] Commit as `feat: add smart file opening actions`.

## Task 5: Windows administrator detection and relaunch

**Files:**
- Create: `src/admin.rs`
- Modify: `src/lib.rs`, `Cargo.toml`

**Interfaces:**
- Produces: `admin::is_elevated() -> io::Result<bool>`, `admin::relaunch_as_admin() -> io::Result<()>`, and `admin::is_uac_cancelled(&io::Error) -> bool`.

- [ ] Add unit tests for `is_uac_cancelled`: raw Windows error 1223 is cancellation; another raw error is not. Keep the error-code predicate separate from user-facing text.
- [ ] Run `cargo test --lib admin`; verify the classifier tests fail before the module exists.
- [ ] Implement `is_elevated` with `OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, ...)` and `GetTokenInformation(TokenElevation, ...)`. Close the token handle on every path and return API errors explicitly.
- [ ] Implement `relaunch_as_admin` using `ShellExecuteW` with the `runas` verb and `current_exe()`. Return success only when Windows reports a successful start; preserve raw Win32 errors so the UI can distinguish `ERROR_CANCELLED` (1223) from other failures.

```rust
pub fn is_uac_cancelled(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_CANCELLED as i32)
}
```

- [ ] Add only the remaining required `windows-sys` features: `Win32_Security` and `Win32_System_Threading` (Task 4 already adds `Win32_UI_Shell`). Keep the dependency pinned at its existing version.
- [ ] Export `pub mod admin;` from `src/lib.rs`.
- [ ] Run `cargo test --lib admin` and `cargo check`; require the Win32 calls and tests to pass.
- [ ] Commit as `feat: add administrator relaunch support`.

## Task 6: Compose the tree, layout, actions, and privilege state

**Files:**
- Modify: `src/ui.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `folder_tree::build_folder_tree`, `format::{format_size, format_modified}`, `admin::{is_elevated, relaunch_as_admin, is_uac_cancelled}`, and the expanded repair actions.
- Produces: a compact header, grouped filters, Folder Tree / Flat List presentation, page-local expansion state, selected-folder recursive filtering, file/folder action buttons, and visible privilege/launch status.

- [ ] Add reducer tests before editing drawing code. Cover: selecting a different tree folder sets `parent_filter`, expands it, resets `page_index` to zero, clears file selection, and marks the query dirty; selecting the active folder toggles only that folder's expansion; toggling the arrow changes only expansion; Flat List/Folder Tree changes presentation without changing the query or pagination; Open With and Open Folder emit the correct repair action/effect; successful, cancelled, and failed admin-relaunch results produce the right state.

```rust
use super::initialized_state;
use crate::scanner::Mode;
use std::path::PathBuf;

let folder = PathBuf::from(r"C:\Photos");
let mut state = initialized_state(Mode::Media);
state.page_index = 2;
state.reduce(ApplicationAction::SelectTreeFolder(folder.clone()));
assert_eq!(state.parent_filter, Some(folder.clone()));
assert_eq!(state.page_index, 0);
assert!(state.query_dirty);
assert!(state.folder_is_expanded(&folder));

let filter_before = state.parent_filter.clone();
state.reduce(ApplicationAction::ToggleTreeFolder(folder.clone()));
assert_eq!(state.parent_filter, filter_before);
```

- [ ] Run the focused UI unit tests and confirm they fail before implementing the new state/actions.
- [ ] Add a `ResultsView` enum (`FolderTree`, `FlatList`), a `HashSet<Vec<u8>>` of expanded folder path keys, and current administrator status/error to the UI/application state. Keep state ephemeral; do not persist a tree or privilege status in the index.
- [ ] Add `ApplicationEffect::RelaunchAdmin` and reducer result actions `AdminRelaunchSucceeded`, `AdminRelaunchCancelled`, and `AdminRelaunchFailed(String)`. Success sets a close-after-relaunch flag; cancellation/failure set a visible status and leave that flag unset. Let the app execute the OS effect, dispatch its result, and send `egui::ViewportCommand::Close` only for success.
- [ ] Add separate `SelectTreeFolder(PathBuf)` and `ToggleTreeFolder(PathBuf)` actions. A name click on a non-active folder sets the recursive filter and expands it. A name click on the active folder toggles its expansion without clearing the filter. An arrow click toggles expansion only. Ensure every filter-changing action uses `invalidate_query`, so page, selection, and offset are reset consistently.

```rust
ApplicationAction::SelectTreeFolder(path) => {
    if self.parent_filter.as_deref().is_some_and(|active| same_path(active, &path)) {
        self.toggle_folder_expanded(&path);
    } else {
        self.parent_filter = Some(path.clone());
        self.expanded_folders.insert(path_key(&path));
        self.invalidate_query();
    }
}
ApplicationAction::ToggleTreeFolder(path) => self.toggle_folder_expanded(&path),
```

- [ ] Implement the shared state helpers `folder_is_expanded(&self, path: &Path) -> bool` and `toggle_folder_expanded(&mut self, path: &Path)`. Both use `path_key(path)` in `expanded_folders`, so UI identity matches the index's path identity.
- [ ] Update `draw_main` to render the compact mode/Admin top bar, grouped existing search/category/drive/parent/month controls and scan controls, then the spacious results area. Preserve first-run consent/setup as-is apart from the shared top bar and status.
- [ ] Update `draw_result_page` to use `folder_tree::build_folder_tree(&state.results)` only for Folder Tree mode and render the unchanged `state.results` in Flat List mode. Render folder arrows and names as distinct controls. Recursively render only expanded nodes; render the associated files as selectable leaves.
- [ ] Keep one selected file and use the existing selection path to enable Open, Open containing folder, and Open with… actions. Use the active `parent_filter` path for the folder's Explorer-open action. Show the Explorer action only when a folder filter is selected.
- [ ] Render `format_size` and `format_modified` in the results table; if date conversion returns an error, show an explicit inline error marker/tooltip rather than a fabricated timestamp. Rename the columns to `Size` and `Modified`.
- [ ] Add `Relaunch as Administrator` when not elevated. Trigger the admin operation only after an explicit click. On successful process start, close the current eframe viewport; on error 1223 keep it open and show a cancellation status; on other errors keep it open and show the failure. Keep the normal non-admin state fully usable.
- [ ] Update `main.rs` to call `admin::is_elevated` at startup and pass its result into `App`; surface detection failure in the UI status while leaving normal execution available.
- [ ] Run focused UI tests, then `cargo test --lib ui`, `cargo test --lib folder_tree`, `cargo test --lib format`, and `cargo check`; require the reducer, tree/list, metadata, open-action, and elevation flows to pass.
- [ ] Commit as `feat: integrate folder browser and admin controls`.

## Task 7: Documentation and full verification

**Files:**
- Modify: `README.md`, `Agent.md`

**Interfaces:**
- Consumes: the completed UI, recursive query, repair actions, and admin module.
- Produces: updated user instructions and an accurate repository module map.

- [ ] Update `README.md` to describe the full-width tree/list switch, page-scoped tree behavior, folder-name versus arrow clicks, recursive Parent filter semantics, readable metadata, Open With fallback rules, Explorer `/select` behavior, Admin status/relaunch, and existing scan/privacy guarantees.

```markdown
## Browsing and opening files

Folder Tree is built from the current filtered page; it does not scan disk.
Click a folder arrow to expand/collapse, or click a folder name to filter
recursively. Flat List shows the same page. Size and modified time are shown
in readable units. Open uses the default app; Open with… shows Windows'
chooser, and Open containing folder selects the file in Explorer.
```

- [ ] Update `Agent.md`'s module map for `admin.rs`, `folder_tree.rs`, `format.rs`, and the Windows launch boundary. Keep its change discipline about lossless `PathBuf` identities and no links/reparse traversal.
- [ ] Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release`.
- [ ] Run the targeted integration suites `cargo test --test index` and `cargo test --test repair` after the full suite to confirm the new filtering and launch behavior at their owning boundaries.
- [ ] Manually run the Windows release binary and verify both modes, filter composition, page-local tree construction, folder name/arrow behavior, file actions, missing-file repair, privilege status, successful UAC relaunch, and UAC cancellation if the test account/environment permits.
- [ ] Review `git diff --check` and the final diff. Confirm only Shiori code/docs changed; keep the cloned `rustyfiles/` directory untouched and do not stage it.
- [ ] Commit as `docs: document integrated file browser behavior`.

## Self-review

- **Spec coverage:** Tasks 1–2 cover the canonical entry, indexed recursive filtering, drive-root boundaries, and page-scoped hierarchy. Tasks 3–4 cover readable metadata, default-open association-code fallback, explicit Open With, missing-file repair, and Explorer selection. Tasks 5–6 cover token detection, UAC, normal execution, layout, status, and distinct folder-name/arrow behavior. Task 7 covers docs and final validation.
- **Placeholder scan:** Each task specifies files, interfaces, failing tests, implementation behavior, commands, and a commit; no unfinished implementation steps remain.
- **Type consistency:** The query continues to use `QueryFilter.parent_folder: Option<PathBuf>`; folder/tree keys use `path_key`; date formatting returns `io::Result<String>`; Windows launch methods return `io::Result<()>`; UAC cancellation is classified from the raw error code.
- **Scope:** The work is one cohesive Shiori feature set with ordered integration tasks. No RustyFiles scanner/index replacement, workspace dependency, automatic indexing, or unrelated feature is included.
