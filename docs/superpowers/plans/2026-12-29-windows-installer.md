# Windows Installer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a Windows Inno Setup installer for Shiori `0.1.0-beta` and document building it and publishing it as a GitHub pre-release asset.

**Architecture:** Keep packaging outside the Rust application in a root-level `installer.iss`. Package only `target\release\shiori.exe`, use the existing ICO for setup branding, and write the generated installer under ignored `dist\`. Document the local build and GitHub release flow in README.

**Tech Stack:** Inno Setup 6 (`ISCC.exe`), Cargo release build, GitHub Releases.

**Spec:** `docs/superpowers/specs/2026-12-29-windows-installer-design.md`

## Global Constraints

- Installer version/name and README release instructions use `0.1.0-beta` and `v0.1.0-beta`, although the Cargo package version is currently `0.1.0`.
- The default install location is `{autopf}\Shiori`, and the directory-selection page is explicitly enabled.
- Package `target\release\shiori.exe` only; use `images\shiori.ico` for the setup icon.
- Provide a Start Menu shortcut and an optional Desktop shortcut.
- Write the installer to `dist\` and ignore generated installer output.
- Do not change Rust source, UI behavior, scan/index behavior, or `plans.txt`.
- Do not install Inno Setup automatically.
- Do not stage or commit implementation changes without separate user approval.

## Review Focus

- **Missing release executable:** build the release binary before compiling; ISCC must not produce an installer without its source executable.
- **Missing or moved ICO:** compilation must fail visibly rather than omit the requested setup icon.
- **Custom drive/folder selection:** the wizard must allow choosing another available drive or custom folder instead of locking installation to Program Files.
- **Optional Desktop shortcut:** it must be unchecked by default and created only when selected; the Start Menu shortcut remains available.
- **Beta version consistency:** the installer filename and README release steps must point to `0.1.0-beta` / `v0.1.0-beta`, not stable `0.1.0`.

---

### Task 1: Add the Inno Setup installer

**Files:**
- Create: `installer.iss`
- Modify: `.gitignore`

**Interfaces:**
- Consumes: `target\release\shiori.exe`, `images\shiori.ico`
- Produces: `dist\Shiori-Setup-0.1.0-beta.exe`

- [ ] **Step 1: Add the installer definition**

Create `installer.iss` with this complete definition:

```ini
#define AppName "Shiori"
#define AppVersion "0.1.0-beta"

[Setup]
AppId={{D3F4713D-5787-4146-9D66-8E1AF58C2713}
AppName={#AppName}
AppVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableDirPage=no
OutputDir=dist
OutputBaseFilename=Shiori-Setup-{#AppVersion}
SetupIconFile=images\shiori.ico
PrivilegesRequired=admin
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "target\release\shiori.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\shiori.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\shiori.exe"; Tasks: desktopicon
```

The explicit `AppId` must remain stable for later installer updates.

- [ ] **Step 2: Ignore generated installers**

Add `dist/` to `.gitignore`; leave all existing ignore rules unchanged.

- [ ] **Step 3: Compile and verify the installer**

Run from the repository root:

```powershell
cargo build --release
ISCC.exe installer.iss
Test-Path .\dist\Shiori-Setup-0.1.0-beta.exe
```

Expected: the release executable exists, ISCC completes successfully, and the final `Test-Path` is `True`. If ISCC is unavailable, do not install it in this task; report that compilation is blocked and retain the documented command for a machine with Inno Setup.

- [ ] **Step 4: Smoke-test the wizard and installed payload**

On a Windows machine with Inno Setup available, launch the generated installer. Confirm the default is `{autopf}\Shiori`, the directory page permits selecting another available drive or custom folder, the Desktop task is initially unchecked, and the Start Menu shortcut is configured. Install to a disposable test folder, verify it contains only `shiori.exe`, and verify the Start Menu and selected Desktop shortcut targets point to that executable. Uninstall without launching Shiori, so no user index/data is created.

### Task 2: Document installer builds and GitHub publishing

**Files:**
- Modify: `README.md`

**Interfaces:**
- Consumes: `installer.iss` output `dist\Shiori-Setup-0.1.0-beta.exe`
- Produces: user-facing instructions for building and attaching the `v0.1.0-beta` pre-release asset

- [ ] **Step 1: Add the installer and release instructions**

Add a short README section that instructs maintainers to build the release executable, install/use Inno Setup 6, and run `ISCC.exe` from a shell where it is on `PATH`:

```powershell
cargo build --release
ISCC.exe installer.iss
```

For the default 64-bit Windows install location when `ISCC.exe` is not on `PATH`, provide this PowerShell alternative:

```powershell
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer.iss
```

Name the resulting file exactly as `dist\Shiori-Setup-0.1.0-beta.exe`. Explain that the script packages only `shiori.exe`, and that `dist\` is generated output.

- [ ] **Step 2: Document uploading the pre-release asset**

In the same section, tell maintainers to create or edit the GitHub Release for tag `v0.1.0-beta`, mark it as a pre-release, upload `dist\Shiori-Setup-0.1.0-beta.exe` under release assets, and publish/save the release.

- [ ] **Step 3: Check documentation consistency**

Review the README section against `installer.iss`: both must use `0.1.0-beta`, the release tag must be `v0.1.0-beta`, and the output path/name must match exactly. Confirm it does not instruct users to upload PDB/build files or application data.

## Completion

After both tasks, re-run the release build and, when available, compile with `ISCC.exe installer.iss`. Confirm `dist/` is ignored, the installer contains only the release executable, and the README's tag/output references agree with the script. Report compiler unavailability explicitly if it remains unavailable. Request separate user approval before staging or committing any implementation changes.
