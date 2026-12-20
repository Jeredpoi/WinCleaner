; WinCleaner installer (Inno Setup 6). Built by .github/workflows/release.yml:
;   iscc /DAppVersion=0.2.0 installer\WinCleaner.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F1D2B8E-3C54-4B7A-9E0A-5C7B1D2E4A90}
AppName=WinCleaner
AppVersion={#AppVersion}
AppVerName=WinCleaner {#AppVersion}
AppPublisher=Jeredpoi
AppPublisherURL=https://github.com/Jeredpoi/WinCleaner
DefaultDirName={autopf}\WinCleaner
DefaultGroupName=WinCleaner
DisableProgramGroupPage=yes
; Per-user install by default (no administrator prompt); the user may choose all-users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=WinCleaner-Setup-{#AppVersion}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\WinCleaner.exe
LicenseFile=..\LICENSE
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\wincleaner.exe"; DestDir: "{app}"; DestName: "WinCleaner.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\WinCleaner"; Filename: "{app}\WinCleaner.exe"
Name: "{autodesktop}\WinCleaner"; Filename: "{app}\WinCleaner.exe"; Tasks: desktopicon

[Run]
; Interactive install: offer to launch. Silent (self-update): always start the new version.
Filename: "{app}\WinCleaner.exe"; Description: "{cm:LaunchProgram,WinCleaner}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\WinCleaner.exe"; Flags: nowait; Check: WizardSilent

[UninstallRun]
Filename: "schtasks.exe"; Parameters: "/Delete /TN ""WinCleaner\AutoClean"" /F"; Flags: runhidden; RunOnceId: "DelAutoClean"
Filename: "schtasks.exe"; Parameters: "/Delete /TN ""WinCleaner\Reminder"" /F"; Flags: runhidden; RunOnceId: "DelReminder"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "WinCleaner"; Flags: uninsdeletevalue dontcreatekey
