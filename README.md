# Shiori

Shiori is a native Windows file indexer and quick launcher written in Rust.
It locally indexes supported media and document metadata, provides indexed
search and filters, and opens files or containing folders with the OS default
applications.

## Supported files

- Media: `.jpg`, `.jpeg`, `.png`, `.webp`, `.gif`, `.bmp`, `.mp4`, `.mkv`,
  `.avi`, `.mov`, `.webm`
- Documents: `.pdf`, `.docx`, `.doc`, `.xlsx`, `.xls`, `.pptx`, `.txt`, `.md`

Extension matching is case-insensitive.

## Privacy and file handling

Shiori uses only local metadata and a local SQLite database. It does not upload
index data or files, and it never moves, modifies, copies, or deletes the
indexed originals.

The database and settings are stored in the current user's OS app-data
directory. They are not stored beside the executable.

## Requirements

- Windows
- Rust and Cargo

## Build and run

Debug build and run:

```powershell
cargo run
```

Optimized release build:

```powershell
cargo build --release
.\target\release\shiori.exe
```

The release executable is built at `target\release\shiori.exe`.

## Development checks

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Run a focused integration suite:

```powershell
cargo test --test index
cargo test --test scanner
cargo test --test repair
cargo test --test classification
```

Run one test by name:

```powershell
cargo test classify_extension
```

## Using Shiori

On first launch, Shiori asks for local-only indexing consent and selected drive
roots. Switching to an unscanned mode does not start a scan automatically.

The window has a compact top bar (Media/Docs mode switch and Administrator
status), a filter and scan section, a results area, and a status bar showing
the current status message, worker state, result count/page, and privilege
level.

Available actions include:

- Full rescan of the active mode
- Recursive rescan of a selected folder
- Search and category, drive, parent-folder, and modified-month filters
- Open a file with the OS default application
- Open a file with a chosen app ("Open with…")
- Open the file's containing folder with the file selected in Explorer
- Open the active folder filter in Explorer

### Browsing results

Results can be shown as a **Folder Tree** or a **Flat List**. The tree is built
only from the current filtered result page, so it stays fast and does not list
every folder on disk.

- Click a folder's arrow to expand or collapse it without changing filters.
- Click a folder's name to filter results to that folder and its subfolders;
  clicking the already-active folder name expands or collapses it.
- Folders that contain only a single subfolder and no files on the page are
  shown as one combined row.
- The parent-folder filter is recursive: it includes all subfolders.
- Sizes are shown in readable units (B, KB, MB, GB) and modification times as
  local `YYYY-MM-DD HH:MM`; hover a size for the exact byte count.
- Double-click a file to open it, or right-click it for Open, Open with…, and
  Open containing folder.

### Opening files

**Open** first launches the OS default application. If Windows reports that no
application is associated with the file type, Shiori shows the Windows
"Open with" chooser instead. **Open with…** always shows the chooser. Missing
files trigger the repair behavior below, and launch failures are reported in
the status bar.

### Administrator mode

Shiori detects at startup whether it runs with Administrator rights. When it
does not, **Relaunch as Administrator** asks Windows (UAC) to start an elevated
instance and closes the current window once that succeeds. Declining the UAC
prompt keeps the current, non-elevated instance running. Administrator mode is
optional; it only helps read folders that standard users cannot access. The
privacy guarantees above apply in both modes.

## Scan and repair behavior

Scans run in the background and can be cancelled. Cancelled or failed work does
not replace the live index. Entries under inaccessible, disconnected, skipped,
or otherwise unverified locations are preserved.

Before opening an indexed file, Shiori verifies the file's path. If the file is
missing, it refreshes the existing parent directory directly. If the parent
itself is missing and verified, it removes matching entries safely. Ambiguous,
permission-denied, or disconnected paths leave the existing index intact.
