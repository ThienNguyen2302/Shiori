# Windows Installer and GitHub Release Design

## Goal

Provide a Windows installer for Shiori that lets users choose an installation
drive or folder, and document how to build it and attach it to the
`v0.1.0-beta` GitHub pre-release. This adds packaging and release guidance only;
application behavior, UI code, and `plans.txt` remain unchanged.

## Repository findings

- `Cargo.toml` names the binary `shiori` and currently reports package version
  `0.1.0`.
- The existing release executable is `target\release\shiori.exe`.
- The release executable is self-contained for this application: SQLite is
  bundled, and the application icon image is embedded. The executable's
  directory also contains build metadata and a PDB, which are not installer
  payloads.
- `images\shiori.ico` is available for the installer icon.
- No installer script or `plans.txt` currently exists.
- Inno Setup's `ISCC.exe` is not on `PATH` or in its common installation paths.

## Design

Add a root-level `installer.iss` for Shiori version `0.1.0-beta`. It will read
only `target\release\shiori.exe`, install it into `{app}`, and use
`images\shiori.ico` as the setup icon. Its default destination is
`{autopf}\Shiori`, with the directory-selection page explicitly enabled so a
user can select another drive or folder. It creates a Start Menu shortcut and
offers an optional Desktop shortcut. The generated installer is named
`Shiori-Setup-0.1.0-beta.exe` and written under `dist\`.

Add `dist/` to `.gitignore` so generated installers are not accidentally
committed. Add a concise README section with the release build and Inno Setup
commands, the output filename, and steps for attaching that file to the
`v0.1.0-beta` GitHub pre-release. The installer version/name and README release
instructions must use the beta version even though the current Cargo package
version is `0.1.0`.

## Build and verification

The documented local sequence is:

1. Run `cargo build --release`.
2. Run `ISCC.exe installer.iss` from the repository root.
3. Confirm `dist\Shiori-Setup-0.1.0-beta.exe` exists.
4. Create or edit the `v0.1.0-beta` GitHub Release as a pre-release and upload
   that installer as an asset.

When Inno Setup is unavailable, report that the installer could not be compiled
and direct the maintainer to install Inno Setup, then run the documented
compiler command. Do not install tools automatically.

## Scope and compatibility

No Rust source, UI behavior, scan/index behavior, or `plans.txt` is changed.
The installer installs the application binary and shortcuts only; it does not
modify the application's per-user data or original files. The generated
installer is an output artifact, not a source-controlled file.
