# Agent.md

## Repository purpose

Shiori is a Windows-native Rust application that indexes local file metadata
and launches files/folders in their default applications. It is not a service,
web application, or content viewer.

## Toolchain and commands

- Rust/ Cargo workspace: `Cargo.toml`
- Build: `cargo build`
- Windows release: `cargo build --release`
- Full tests: `cargo test`
- Format check: `cargo fmt --check`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Single test: `cargo test <test_name>`
- Integration suites: `cargo test --test index`,
  `cargo test --test scanner`, `cargo test --test repair`, or
  `cargo test --test classification`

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
- `ui/mod.rs`: public UI types, shared state and egui update.
- `ui/state.rs`, `ui/reducer.rs`, `ui/workflows.rs`: state helpers, action
  handling, and scan/repair workflows.
- `ui/app.rs`: startup, effects, worker channels, and database refresh.
- `ui/dialogs.rs`, `ui/controls.rs`, `ui/results.rs`: dialogs, controls,
  status, and folder tree/flat list rendering.
- `ui/tests/`: existing UI unit tests and shared fixtures.
- `ui/scan_menu.rs`: scan menu model and available actions.
- `ui/theme.rs`: egui theme and visual styling.

`main.rs` validates an elevated scan handoff's user identity before resolving
the per-user database. Ordinary application startup never starts a scan.

## Change discipline

- Target roughly 200-400 lines for cohesive source files. At roughly 500-600
  lines, consider splitting cohesive submodules when adding significant
  responsibilities instead of piling unrelated logic into large files.
  Preserve behavior, public and crate module paths, and scan, elevation,
  indexing, and filtering invariants.
- Keep configuration and database data under the OS user data directory.
- Start scans only after explicit user action; validate same-user elevated
  handoffs and saved consent before continuing.
- Preserve indexed entries under unverified or inaccessible locations.
- Commit scan and repair mutations transactionally.
- Use the existing scanner boundaries and injected filesystem/launcher
  dependencies for focused tests.
- Keep path comparisons component-aware. Do not replace `PathBuf` identity with
  display text or prefix matching.
- Do not follow directory links or reparse points.
- Keep full and selected-folder rescans mode-specific.
- Add targeted tests for any new classification, scan, query, reconciliation,
  or repair behavior.

