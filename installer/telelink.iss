; The Windows installer. Run it through tools/installer.py, which says where the files are.
; It installs for one user and needs no administrator rights.

#define Name "TeleLink"
#define Maker "Ruchira Edirisinghe"
#define Home "https://github.com/ruchira-edirisinghe/telelink"

[Setup]
; Never change this: Windows finds the installed version by it.
AppId={{6B0E3F52-0C5B-4C0E-9B6D-3A1D7E5F2C48}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher={#Maker}
AppPublisherURL=https://ruchiraedirisinghe.is-a.dev/
AppSupportURL={#Home}/issues
AppUpdatesURL={#Home}/releases
AppCopyright=Copyright (C) 2026 {#Maker}
VersionInfoVersion={#Version}
VersionInfoDescription={#Name} Setup
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
; Every version has the same AppId and folder, so one replaces the other.
#if Arch == "x86"
ArchitecturesAllowed=x86compatible
#elif Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0.17763
OutputDir={#Out}
OutputBaseFilename=TeleLink-Setup-{#Version}-{#Arch}
SetupIconFile=..\assets\brand\icon.ico
WizardStyle=modern
WizardImageFile={#Work}\side.bmp
WizardSmallImageFile={#Work}\small.bmp
UninstallDisplayName={#Name}
UninstallDisplayIcon={app}\telelink.exe
Compression=lzma2/max
SolidCompression=yes
; Open windows are asked to close before files are replaced.
CloseApplications=yes
RestartApplications=no
AppMutex=app.telelink.running

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Build}\telelink.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Build}\tdjson.dll"; DestDir: "{app}"; Flags: ignoreversion
; Microsoft's C++ runtime. Many computers do not have it.
Source: "{#Runtime}\vcruntime140.dll"; DestDir: "{app}"; Flags: ignoreversion
#if Arch != "x86"
Source: "{#Runtime}\vcruntime140_1.dll"; DestDir: "{app}"; Flags: ignoreversion
#endif
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; The same name the notifications use, so that Windows sees one app.
Name: "{autoprograms}\{#Name}"; Filename: "{app}\telelink.exe"; AppUserModelID: "app.telelink"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\telelink.exe"; AppUserModelID: "app.telelink"; Tasks: desktop

[Run]
Filename: "{app}\telelink.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[Registry]
; Written by the app itself for its notifications.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\app.telelink"; Flags: dontcreatekey uninsdeletekey

[Code]
// The app is closed by now, AppMutex sees to that. What still runs only waits between an AI assistant and
// the app, and would keep the program from being replaced. The assistant starts it again when it needs it.
procedure StopHelpers;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM telelink.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopHelpers;
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
begin
  if Step = usUninstall then
    StopHelpers;
  // A silent uninstall keeps the data.
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox('Remove your TeleLink data from this PC too?' + #13#10#13#10 +
      'That is the login, your API details, tags, settings and downloaded files. Secret chats are lost. Your other chats stay with Telegram.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{localappdata}\TeleLink'), True, True, True);
      Exec(ExpandConstant('{sys}\cmdkey.exe'), '/delete:"chat database.TeleLink"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    end;
end;
