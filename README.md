<h1 align="center">
  <img src="images/shiori.png" alt="Shiori" width="96">
  <br>
  Shiori
</h1>

<p align="center">
  <a href="#download"><b>Download</b></a>
  &nbsp;·&nbsp;
  <a href="#build-and-run">Build</a>
  &nbsp;·&nbsp;
  <a href="#using-shiori">Usage</a>
  &nbsp;·&nbsp;
  <a href="#license">License</a>
</p>

<p align="center">
  A native Windows file indexer and quick launcher written in Rust. Shiori indexes
  supported file metadata locally, provides indexed search and filters, and opens
  files or containing folders with the OS default applications.
</p>

## Requirements

- Windows
- Rust stable with Cargo and the MSVC toolchain
- Visual Studio C++ Build Tools with the Windows SDK for the MSVC linker and
  native dependencies

## Download

**[Download the latest installer](https://github.com/ThienNguyen2302/Shiori/releases/latest/download/Shiori-Setup-0.1.0-beta.exe)** · built from
`target\release\shiori.exe` via Inno Setup 6.

> The installer packages only `target\release\shiori.exe` and is written to
> `dist\Shiori-Setup-0.1.0-beta.exe`. The generated `dist\` directory is ignored
> by Git. The installer lets users choose an installation folder, creates a
> Start Menu shortcut, and offers an optional Desktop shortcut. Run the
> downloaded `.exe` and follow the wizard; Shiori launches without a console
> window in release builds.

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

## Build and publish the Windows installer

Install Inno Setup 6, then from the repository root build the application and
compile the installer:

```powershell
cargo build --release
ISCC.exe installer.iss
```

If `ISCC.exe` is not on `PATH`, run it from its default 64-bit installation
location instead:

```powershell
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer.iss
```

The installer packages only `target\release\shiori.exe` and is written to
`dist\Shiori-Setup-0.1.0-beta.exe`. The generated `dist\` directory is ignored
by Git. The installer lets users choose an installation folder, creates a
Start Menu shortcut, and offers an optional Desktop shortcut.

To publish it, create or edit the GitHub Release for tag `v0.1.0-beta`, mark
the release as a pre-release, upload
`dist\Shiori-Setup-0.1.0-beta.exe` as a release asset, and publish/save the
release.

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

Before the first scan, Shiori asks for local-only indexing consent and confirms
the first-run drive selection. These choices are saved only after you confirm.
The scan target controls the actual scan scope. Use the single **Scan ▾** menu
to rescan the current custom target, scan **All available drives**, or choose
**Choose a folder/drive…**. The picker opens a native Windows folder/drive
selection; cancelling it changes nothing. The chosen target is saved for later
scans, and its drive/folder filters and page are reset.

Scans are explicit and apply to the active mode only. **Rescan current target**
repeats the exact custom target and never widens it to All. If a saved custom
target is invalid, missing, or cannot be verified, Shiori reports that, preserves
unverified entries, and does not fall back to scanning All. A scan recursively
scans its target and merges results into the shared index. A custom scan updates
only verified locations inside its target and mode; entries outside the target
and entries in inaccessible, skipped, disconnected, or otherwise unverified
locations are preserved. **Rescan selected folder** recursively scans the
selected result's folder, next to the file actions. Switching between Media and
Docs does not start a scan.

When running without Administrator rights, a scan opens a confirmation
with **Full Scan (Administrator)**, **Standard Scan**, and **Cancel**. The
standard option scans with current permissions. The Administrator option asks
Windows UAC to start the same application with the exact requested mode and
target; the elevated process continues only for the same Windows user and
requires the saved indexing consent. If UAC is cancelled, the current window
stays open and no scan starts. If UAC uses a different administrator account,
Shiori will not access the original user's index or continue the scan. Already
elevated instances start an explicitly requested scan without this prompt.

Scans run in the background. A progress popup shows the mode, target, visited
count, and current directory with an animated bar. The scanner reports no total,
so there is no percentage. Cancelling from **Cancel** or the popup's **X** asks
the worker to stop; the popup stays open until the worker reports a terminal
result. Results are staged until a scan completes;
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
category, drive, parent folder (including its subfolders), and modified
month/year. Select a result to open the file with its default application or a
chosen app, or to open its containing folder; double-click also opens a file.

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

## Optional source-length hook

Enable the repository's pre-commit hook once per clone:

```powershell
git config core.hooksPath .githooks
```

The hook checks staged Rust files under `src/`. It warns above 500 lines
and blocks files above 800 lines. Existing files already above 800 lines
may be committed only if they do not grow; they still produce a warning.
Split oversized files into cohesive modules. In an emergency, bypass the
hook with `git commit --no-verify`.

## Using Shiori

The window has a compact top bar (Media/Docs mode switch), wrapped filter and
scan controls, a scrollable results area, and a status bar showing the current
message, worker state, result count/page, and privilege level. Long target
paths are shortened in the control and shown in full on hover; narrow windows
wrap the controls instead of hiding their actions.

Available actions include:

- Use **Scan ▾** to rescan the current target, scan all available drives, or choose a folder/drive
- Cancel an active scan from the progress popup
- Rescan a selected folder from the result actions
- Search and category, drive, parent-folder, and modified-month filters
- Open a file with the OS default application
- Open a file with a chosen app ("Open with…")
- Open the file's containing folder with the file selected in Explorer
- Open the active folder filter in Explorer

### Browsing results

Results can be shown as a **Folder Tree** or a **Flat List**. The tree is
anchored at each drive root (for example `C:\`) and shows the intermediate
ancestor folders down to every matching file, so a deep folder such as
`C:\Users\HP\Screenshots` is never shown as a disconnected top-level root. The
tree reflects every file matching the current mode and filters, loaded from
the index in pages rather than from the full result list.
The toolbar's Previous/Next controls and page summary appear only in Flat List.

- Scanning another folder on the same drive merges into the existing tree
  without rescanning the whole drive or dropping existing branches.
- When results change, ancestors of folders with matching files are expanded
  automatically so the matching contents are visible. Collapsing a folder
  keeps it collapsed until the next filter or scan change.
- Click a folder's arrow to expand or collapse it without changing filters.
- Click a folder's name to filter results to that folder and its subfolders;
  clicking the already-active folder name expands or collapses it.
- Long folder names are truncated; hover to see the full path.
- Folders that contain only a single subfolder and no direct files are
  shown as one combined row.
- The parent-folder filter is recursive: it includes all subfolders.
- Sizes are shown in readable units (B, KB, MB, GB) and modification times as
  local `YYYY-MM-DD HH:MM`; hover a size for the exact byte count.
- Double-click a file to open it, or right-click it for Open, Open with…, and
  Open containing folder.

### Opening files

## Contributing

Issues, comments, and pull requests are welcome. By submitting a contribution,
you agree it is licensed under the same non-commercial terms as the project
(see [LICENSE](LICENSE)). Commercial use of the project or any derivative work
requires the copyright holder's written permission.

## License

Shiori is released under a custom non-commercial license. See [LICENSE](LICENSE).
Commercial use, redistribution, or derivative works require the explicit written
permission of the copyright holder.


**Open** first launches the OS default application. If Windows reports that no
application is associated with the file type, Shiori shows the Windows
"Open with" chooser instead. **Open with…** always shows the chooser. Missing
files trigger the repair behavior described above, and launch failures are
reported in the status bar.

### Administrator mode

Shiori detects whether it runs with Administrator rights and shows that status
in the status area. Elevation is offered only as part of an explicit scan
request. The one-time handoff carries the requested mode and native scan
targets, and the elevated instance validates the original user's SID and
consent before continuing. A different administrator account cannot continue
the original user's scan. Administrator access may let a scan read locations
that standard users cannot; inaccessible or unverified locations are still
preserved and reported.

### Missing-file notice

When opening a stale indexed file confirms that it is missing, Shiori repairs
the index and shows a dismissible notice that the file was deleted or does not
exist. If its parent is accessible, repair refreshes only that folder's direct
entries for the active mode. If the parent is confirmed missing and its drive
is verified, Shiori removes the missing subtree from the index in both modes.
It never deletes the original file or folder. If the location cannot be
verified, or repair fails or is cancelled, Shiori preserves the index entries
and reports the problem instead of claiming the file was removed.

