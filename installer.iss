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
