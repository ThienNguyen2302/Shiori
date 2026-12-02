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
- `config.rs`: per-user data directory and database path.
- `scanner.rs`: extension classification, traversal, exclusions, scan events,
  and cancellation.
- `index.rs`: SQLite schema, settings, filtering/pagination, reconciliation,
  and repair removal.
- `paths.rs`: Windows-aware path encoding and component-boundary helpers.
- `repair.rs`: launch and missing-file/folder self-healing.
- `ui.rs`: egui state, worker channels, actions, filters, and native UI.

## Change discipline

- Keep configuration and database data under the OS user data directory.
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

