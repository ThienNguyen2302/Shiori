# Source Folder Organization Design

## Goal

Organize `src` by domain while preserving application behavior and existing
public and crate-level module paths. This is a structural refactor only.

## Proposed layout

```text
src/
  main.rs
  lib.rs
  ui/
    mod.rs          <- ui.rs
    theme.rs
    scan_menu.rs
  scan/
    scanner.rs
    scan_target.rs
    picker.rs
  index/
    mod.rs          <- index.rs
    folder_tree.rs
    repair.rs
  system/
    admin.rs
    config.rs
    paths.rs
    format.rs
```

The current checkout has a single `ui.rs`; move it intact rather than splitting
it into new submodules. All other files retain their names.

## Module mapping and imports

Keep the existing root-level Rust modules and use explicit file paths in
`src/lib.rs`:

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

Directories are organizational only: they do not introduce new Rust module
namespaces. Existing `crate::` imports, `shiori::` imports, visibility,
entry points, and integration tests remain unchanged. Source-location metadata
necessarily reflects the moved files.

Update the current source module map in `Agent.md` to reflect the new file
locations. Leave historical plans and specifications unchanged.

## Scope and invariants

- Move files and update module declarations and directly related documentation
  only; do not change logic, layout, scan, elevation, indexing, or filtering.
- Preserve error handling, concurrency, storage, and original-file safety.
- Do not add dependencies or new public module paths.

## Verification

Review the diff to confirm moved source contents are unchanged and each old
module maps to the intended file. Verify that existing imports remain intact.
This machine has no Rust or Cargo; run the following on a machine that does:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
