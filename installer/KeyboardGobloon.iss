; Keyboard Gobloon installer (Inno Setup 6).
; Build: iscc /DAppVersion=0.1.0 installer\KeyboardGobloon.iss  (after `cargo build --release`)
; Output: target\installer\KeyboardGobloon-<version>-setup.exe

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define AppName "Keyboard Gobloon"
#define AppExe "KeyboardGobloon.exe"

[Setup]
AppId={{89526287-E0D6-4D1A-AE8F-54B75C8933D4}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=h0use
AppPublisherURL=https://github.com/h0useRus/KeyboardGobloon
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
OutputDir=..\target\installer
OutputBaseFilename=KeyboardGobloon-{#AppVersion}-setup
#if FileExists(SourcePath + "..\assets\icon\KeyboardGobloon.ico")
SetupIconFile=..\assets\icon\KeyboardGobloon.ico
#endif
UninstallDisplayIcon={app}\{#AppExe}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; No drivers: installs for the current user without administrator rights (the dialog offers
; all users too).
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
; The running app and the open panel hold these mutexes (kbg-platform instance.rs, update.rs):
; setup and uninstall ask to close them first.
AppMutex=KeyboardGobloon.instance,KeyboardGobloon.panel

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
en.DesktopIcon=Create a desktop shortcut
ru.DesktopIcon=Создать ярлык на рабочем столе
en.Autostart=Start with Windows
ru.Autostart=Запускать вместе с Windows

[Tasks]
Name: "autostart"; Description: "{cm:Autostart}"
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
; The panel (opened from the tray icon).
Source: "..\target\release\KeyboardGobloonSettings.exe"; DestDir: "{app}"; Flags: ignoreversion
; Voice typing, started by its hotkey; under the GPL, unlike the rest.
Source: "..\target\release\KeyboardGobloonVoice.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\keyboard-gobloon-voice\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-VOICE.txt"; Flags: ignoreversion
Source: "..\assets\VOICE-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\lang\*.ftl"; DestDir: "{app}\lang"; Flags: ignoreversion
; English and Russian language packs (release.yml downloads them from the `packs` release).
Source: "..\target\release\packs\*.lng"; DestDir: "{app}\packs"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; "Start with Windows". Later the app sets this value itself, so an update leaves it alone (the
; task remembered from the first install would turn it on again); uninstall always removes it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "KeyboardGobloon"; ValueData: """{app}\{#AppExe}"""; Tasks: autostart; Check: not IsUpdate
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "KeyboardGobloon"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; An update started by the panel (/UPDATE=1, silent): start the app again.
Filename: "{app}\{#AppExe}"; Flags: nowait runasoriginaluser; Check: IsUpdate

[UninstallRun]
; The copy with administrator rights in Program Files and its scheduled task (kbg-platform
; admin.rs), when the user switched it on: Windows asks for the rights only then.
Filename: "{app}\{#AppExe}"; Parameters: "--admin-remove"; RunOnceId: "AdminCopy"

[UninstallDelete]
; The downloaded language model (2.9 GB) and speech models; the settings stay.
Type: filesandordirs; Name: "{userappdata}\KeyboardGobloon\ai"
Type: filesandordirs; Name: "{userappdata}\KeyboardGobloon\voice"

[Code]
{ Started by Keyboard Gobloon's updater (the panel runs the new setup with /UPDATE=1). }
function IsUpdate(): Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

{ A download of the language model runs without a window and would keep the panel's exe in use:
  pause it (download.rs watches for this file). It goes on when the user continues it. }
procedure PauseModelDownload();
var
  Waited: Integer;
begin
  if not CheckForMutexes('KeyboardGobloon.download') then
    Exit;
  SaveStringToFile(ExpandConstant('{userappdata}\KeyboardGobloon\ai\stop'), '', False);
  Waited := 0;
  while CheckForMutexes('KeyboardGobloon.download') and (Waited < 5000) do
  begin
    Sleep(100);
    Waited := Waited + 100;
  end;
end;

{ An update: asks the app to exit (its hidden window, kbg-platform tray.rs) and gives it and the
  closing panel up to 15 seconds. Here administrator rights, when needed, are granted already. }
function InitializeSetup(): Boolean;
var
  Waited: Integer;
  App: HWND;
begin
  if IsUpdate() then
  begin
    App := FindWindowByClassName('KeyboardGobloon.tray');
    if App <> 0 then
      PostMessage(App, 16 { WM_CLOSE }, 0, 0);
    Waited := 0;
    while CheckForMutexes('KeyboardGobloon.instance,KeyboardGobloon.panel') and (Waited < 15000) do
    begin
      Sleep(250);
      Waited := Waited + 250;
    end;
  end;
  PauseModelDownload();
  Result := True;
end;

function InitializeUninstall(): Boolean;
begin
  PauseModelDownload();
  Result := True;
end;
