# Source Folder Organization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Group source files by domain without changing behavior or existing Rust module paths.

**Architecture:** Keep every existing module at the crate root and map it to its new physical location using `#[path]` in `src/lib.rs`. The domain folders are not new Rust namespaces; move the existing UI and index modules intact.

**Tech Stack:** Rust 2026, Cargo, PowerShell, existing egui and SQLite application.

## Global Constraints

- Keep `src/main.rs` and `src/lib.rs` at the source root.
- Move files and update module declarations and directly related documentation only.
- Do not change logic, layout, scan, elevation, indexing, filtering, error handling, concurrency, storage, or original-file safety.
- Preserve existing public and crate-level module paths and visibility; add no dependencies or public module paths.
- Do not split `ui.rs` or rewrite historical plans and specifications.
- Do not run Cargo on this machine; run the specified checks on another machine with Rust and Cargo.
- Preserve any unrelated user changes. If existing changes conflict with the moves, stop and ask before proceeding.

---

### Task 1: Move the modules without changing their contents

**Files:**
- Move: `src/ui.rs` to `src/ui/mod.rs`; `src/theme.rs` to `src/ui/theme.rs`; `src/scan_menu.rs` to `src/ui/scan_menu.rs`.
- Move: `src/scanner.rs` to `src/scan/scanner.rs`; `src/scan_target.rs` to `src/scan/scan_target.rs`; `src/picker.rs` to `src/scan/picker.rs`.
- Move: `src/index.rs` to `src/index/mod.rs`; `src/folder_tree.rs` to `src/index/folder_tree.rs`; `src/repair.rs` to `src/index/repair.rs`.
- Move: `src/admin.rs` to `src/system/admin.rs`; `src/config.rs` to `src/system/config.rs`; `src/paths.rs` to `src/system/paths.rs`; `src/format.rs` to `src/system/format.rs`.
- Modify: `src/lib.rs`, `Agent.md`.
- Verify unchanged: `src/main.rs`, `tests/classification.rs`, `tests/index.rs`, `tests/repair.rs`, `tests/scanner.rs`, `Cargo.toml`, `Cargo.lock`.

**Interfaces:**
- Consumes: the existing root modules `admin`, `config`, `folder_tree`, `format`, `index`, `paths`, `picker`, `repair`, `scan_menu`, `scan_target`, `scanner`, `theme`, and `ui`.
- Produces: the same root modules and unchanged `shiori::` and `crate::` paths, backed by files in domain directories.

- [x] **Step 1: Inspect the worktree and move destinations**

  Run from the repository root:

  ```powershell
  git --no-pager status --short
  Get-ChildItem -Path src -Recurse -File | Select-Object -ExpandProperty FullName
  ```

  Preserve unrelated changes. Confirm every source exists and each destination is
  absent; stop if changes conflict with the planned moves. The move command
  below also checks all paths before creating directories or moving files.

- [x] **Step 2: Move the files and verify their bytes**

  Run this block from the repository root in one PowerShell session:

  ```powershell
  $ErrorActionPreference = 'Stop'
  $moves = @(
      ,@('src\ui.rs', 'src\ui\mod.rs')
      ,@('src\theme.rs', 'src\ui\theme.rs')
      ,@('src\scan_menu.rs', 'src\ui\scan_menu.rs')
      ,@('src\scanner.rs', 'src\scan\scanner.rs')
      ,@('src\scan_target.rs', 'src\scan\scan_target.rs')
      ,@('src\picker.rs', 'src\scan\picker.rs')
      ,@('src\index.rs', 'src\index\mod.rs')
      ,@('src\folder_tree.rs', 'src\index\folder_tree.rs')
      ,@('src\repair.rs', 'src\index\repair.rs')
      ,@('src\admin.rs', 'src\system\admin.rs')
      ,@('src\config.rs', 'src\system\config.rs')
      ,@('src\paths.rs', 'src\system\paths.rs')
      ,@('src\format.rs', 'src\system\format.rs')
  )
  foreach ($move in $moves) {
      if (-not (Test-Path -LiteralPath $move[0] -PathType Leaf)) {
          throw "Missing source: $($move[0])"
      }
      if (Test-Path -LiteralPath $move[1]) {
          throw "Destination already exists: $($move[1])"
      }
  }
  $hashes = @{}
  foreach ($move in $moves) {
      $hashes[$move[1]] = (Get-FileHash -LiteralPath $move[0] -Algorithm SHA256).Hash
  }
  foreach ($directory in @('src\ui', 'src\scan', 'src\index', 'src\system')) {
      if (-not (Test-Path -LiteralPath $directory -PathType Container)) {
          New-Item -ItemType Directory -Path $directory | Out-Null
      }
  }
  foreach ($move in $moves) {
      Move-Item -LiteralPath $move[0] -Destination $move[1]
      if ((Get-FileHash -LiteralPath $move[1] -Algorithm SHA256).Hash -ne $hashes[$move[1]]) {
          throw "Content changed during move: $($move[1])"
      }
  }
  Write-Output 'All 13 moved files match their original hashes.'
  ```

  Expected: the final success message and no errors. If interrupted, inspect the
  worktree and complete only the remaining moves; do not overwrite or reset files.

- [x] **Step 3: Map existing root modules to the moved files**

  Replace the contents of `src/lib.rs` with:

  ```rust
  #[path = "system/admin.rs"]
  pub mod admin;
  #[path = "system/config.rs"]
  pub mod config;
  #[path = "index/folder_tree.rs"]
  pub mod folder_tree;
  #[path = "system/format.rs"]
  pub mod format;
  #[path = "index/mod.rs"]
  pub mod index;
  #[path = "system/paths.rs"]
  pub mod paths;
  #[path = "scan/picker.rs"]
  pub mod picker;
  #[path = "index/repair.rs"]
  pub mod repair;
  #[path = "ui/scan_menu.rs"]
  pub mod scan_menu;
  #[path = "scan/scan_target.rs"]
  pub mod scan_target;
  #[path = "scan/scanner.rs"]
  pub mod scanner;
  #[path = "ui/theme.rs"]
  pub mod theme;
  #[path = "ui/mod.rs"]
  pub mod ui;
  ```

  Do not introduce nested `mod` declarations or edit imports or tests.

- [x] **Step 4: Update the current module map**

  In `Agent.md`, replace only the module map with the following:

  ```markdown
  ## Module map

  - `main.rs`: native entry point.
  - `system/config.rs`: per-user data directory and database path.
  - `scan/scanner.rs`: extension classification, traversal, exclusions, scan events,
    and cancellation.
  - `scan/scan_target.rs`: validates All/Custom targets and converts them into
    recursive scan scopes.
  - `scan/picker.rs`: native Windows folder picker; runs on a dedicated STA thread.
  - `index/mod.rs`: SQLite schema, consent and scan-target settings, one-time
    elevated scan handoffs, filtering/pagination, reconciliation, and repair
    removal.
  - `system/paths.rs`: Windows-aware path encoding and component-boundary helpers.
  - `index/folder_tree.rs`: builds the page-scoped folder tree from query results.
  - `system/format.rs`: human-readable size and modified-time formatting.
  - `system/admin.rs`: Administrator and current-user SID detection, secure scan
    handoff arguments, and UAC relaunch (`ShellExecuteW` `runas`).
  - `index/repair.rs`: launch and missing-file/folder self-healing. The Windows launch
    boundary (`SystemRepairLauncher`) opens with the default app via
    `ShellExecuteW`, shows the Open With chooser via
    `rundll32.exe shell32.dll,OpenAs_RunDLL`, and selects files with
    `explorer.exe /select`. Tests inject a `RepairLauncher` instead.
  - `ui/mod.rs`: egui state, worker channels, scan-target picker and confirmation,
    scan handoff, filters, folder tree/flat list views, repair notices, and
    native UI.
  - `ui/scan_menu.rs`: scan menu model and available actions.
  - `ui/theme.rs`: egui theme and visual styling.
  ```

  Leave the paragraph immediately following the map and all other sections intact.

- [x] **Step 5: Review the structural change**

  ```powershell
  git --no-pager status --short
  git --no-pager diff --check
  git --no-pager diff -- src\lib.rs Agent.md
  Get-ChildItem -Path src -Recurse -File | Select-Object -ExpandProperty FullName
  ```

  Confirm the tree and all 13 mappings match the design, source hashes passed,
  and only the intended moves, module declarations, and documentation changed.
  Untracked moved files are shown by `git status`, not by ordinary `git diff`.
  No new behavior warrants a new test; existing unit and integration tests
  provide regression coverage.

- [ ] **Step 6: Verify on another machine**

  On a machine with Rust and Cargo, from the repository root run each command:

  ```powershell
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```

  Expected: all three commands exit successfully. Report any failure explicitly;
  the refactor is not verified until these checks pass. Do not claim they passed
  when the other machine is unavailable.
