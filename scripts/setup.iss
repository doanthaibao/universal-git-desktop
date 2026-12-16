; The per-user installer for Windows: the program lands in the user's own
; Programs folder, so installing never asks for an administrator.
;
;   iscc /DMyAppVersion=0.18.0 scripts\setup.iss

#define MyAppName "Universal Git Desktop"
#ifndef MyAppVersion
#define MyAppVersion "0.0.0"
#endif

[Setup]
AppId={{8C3D2A1E-4F6B-4E0D-9A7C-1B5E3D2F9A08}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=doanthaibao
AppPublisherURL=https://github.com/doanthaibao/universal-git-desktop
AppSupportURL=https://github.com/doanthaibao/universal-git-desktop/issues
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
PrivilegesRequired=lowest
OutputDir=..\target\bundle
OutputBaseFilename=Universal-Git-Desktop-{#MyAppVersion}-setup
SetupIconFile=..\crates\mergeline-app\assets\icon.ico
UninstallDisplayIcon={app}\mergeline.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0
ArchitecturesAllowed=x64compatible
; A running copy closes itself before its files are replaced — the app is
; only ever updating from inside itself at that point.
CloseApplications=yes
UninstallDisplayName={#MyAppName}
LicenseFile=..\LICENSE
DisableProgramGroupPage=yes

[Files]
Source: "..\target\release\mergeline.exe"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "desktopicon"; Description: "A shortcut on the desktop"; Flags: unchecked

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\mergeline.exe"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\mergeline.exe"; Tasks: desktopicon

[Run]
; Offers to start the app when the wizard closes; on the silent update the
; app runs the installer itself and starts again from its own code.
Filename: "{app}\mergeline.exe"; Description: "Open {#MyAppName}"; Flags: postinstall nowait skipifsilent runasoriginaluser
