# Shiori

Shiori is a native Windows file indexer and quick launcher written in Rust. It
indexes supported file metadata locally, provides indexed search and filters,
and opens files or containing folders with the OS default applications.

## Requirements

- Windows
- Rust stable with Cargo and the MSVC toolchain
- Visual Studio C++ Build Tools with the Windows SDK for the MSVC linker and
  native dependencies

## Build and run

From the repository root, build the optimized Windows application:

```powershell
cargo build --release
```

The executable is `target\release\shiori.exe`. Run it from PowerShell with:

```powershell
.\target\release\shiori.exe
```

The release build bundles SQLite and produces a single executable; it does not
need a separately installed SQLite DLL or a web runtime.

## Local data and privacy

Shiori stores its SQLite index (`index.sqlite3`), settings, selected drives,
consent, and per-mode scan state in the current Windows user's local
application-data directory, resolved by the `directories` crate. It never
stores application data beside the executable.

Shiori indexes metadata only. Indexing and search stay on this device: Shiori
does not upload files or index data, and it does not copy, move, modify, or
delete indexed original files. Removing a missing folder from the index only
removes its database entries.

## Supported files

Extension matching is case-insensitive.

- **Media images:** `.jpg`, `.jpeg`, `.png`, `.webp`, `.gif`, `.bmp`
- **Media videos:** `.mp4`, `.mkv`, `.avi`, `.mov`, `.webm`
- **Docs:** `.pdf`, `.docx`, `.doc`, `.xlsx`, `.xls`, `.pptx`, `.txt`, `.md`

## First launch and scans

Before the first scan, Shiori asks for local-only indexing consent and lets you
select drive roots. Consent and drive selection are saved only after you
confirm the setup. Scans are explicit and apply to the active mode only:

- **Full rescan** scans the selected drives for the current mode.
- **Rescan Selected Folder** scans the selected folder and its descendants for
  the current mode.
- Switching between Media and Docs does not start a scan. An unscanned mode
  shows an empty state and requires an explicit scan action.

Scans run in the background. The interface shows progress and the current
directory, and offers cancellation. Results are staged until a scan completes;
cancelling leaves the previous live index unchanged. On completion, Shiori
updates verified areas and preserves existing entries under inaccessible,
disconnected, skipped, or otherwise unverified locations. Warnings and failures
are surfaced in the application.

By default, traversal skips directories whose names match these entries
case-insensitively:

- `Windows`
- `Program Files`
- `Program Files (x86)`
- `AppData`
- `$RECYCLE.BIN`
- `System Volume Information`
- `.git`
- `node_modules`

Directory links and reparse points are not followed.

## Search, open, and repair

Search matches file name, extension, or path. Results can be filtered by
category, drive, parent folder, and modified month/year. Select a result to open
the file or its containing folder with the OS default application; double-click
also opens a file.

If an indexed file is missing, Shiori checks its parent before opening:

- If the parent is present and accessible, Shiori refreshes only the files
  directly in that folder for the active mode. This repair is non-recursive and
  does not open a different file.
- If the parent is definitively missing and its drive is accessible, Shiori
  removes that folder's indexed subtree from both modes.
- If the parent or drive cannot be verified, Shiori preserves the existing
  index and reports the problem.

## Development checks

Run the distribution verification from the repository root:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Focused integration suites:

```powershell
cargo test --test index
cargo test --test scanner
cargo test --test repair
cargo test --test classification
```

Run a single test by name:

```powershell
cargo test classify_extension
```
