; Per-user installer: no administrator rights needed. Built by GitHub Actions (release.yml).
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{6F4C2B7E-3D1A-4E8B-9C55-2A7D0E1F9B31}
AppName=Scour
AppVersion={#Version}
AppPublisher=Scour contributors
AppPublisherURL=https://github.com/{#Repo}
DefaultDirName={localappdata}\Programs\Scour
DefaultGroupName=Scour
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Scour-{#Version}-setup
SetupIconFile=..\assets\scour.ico
UninstallDisplayIcon={app}\Scour.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE

[Files]
Source: "..\target\release\scour.exe"; DestDir: "{app}"; DestName: "Scour.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Scour"; Filename: "{app}\Scour.exe"
Name: "{userdesktop}\Scour"; Filename: "{app}\Scour.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\Scour.exe"; Description: "Start Scour"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Remove sign-in entries and the scheduled task before the files go.
Filename: "{app}\Scour.exe"; Parameters: "--remove-automation"; RunOnceId: "RemoveAutomation"; Flags: runhidden
