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
LicenseFile=..\LICENSE
; The pictures come from tools/installer-art.py, each for displays at 100, 150 and 200 percent.
WizardStyle=modern dark hidebevels includetitlebar
WizardBackColor=#0c2222
WizardImageBackColor=#0c2222
WizardSmallImageBackColor=#0c2222
WizardImageFile=art\side.png,art\side-150.png,art\side-200.png
WizardImageStretch=yes
WizardSmallImageFile=art\small.png,art\small-150.png,art\small-200.png
WizardBackImageFile=art\back.png,art\back-150.png,art\back-200.png
DisableWelcomePage=no
; The last page before the installation has its own list.
DisableReadyMemo=yes
UninstallDisplayName={#Name}
UninstallDisplayIcon={app}\telelink.exe
Compression=lzma2/max
SolidCompression=yes
; Open windows are asked to close before files are replaced.
CloseApplications=yes
RestartApplications=no
AppMutex=app.telelink.running

[Messages]
SetupAppRunningError=TeleLink is still running.%n%nRight-click its icon next to the clock and choose Quit TeleLink. Then click OK to go on, or Cancel to leave Setup.
UninstallAppRunningError=TeleLink is still running.%n%nRight-click its icon next to the clock and choose Quit TeleLink. Then click OK to go on, or Cancel to keep it.
WelcomeLabel1=Welcome to TeleLink
WelcomeLabel2=An independent app for your Telegram account, free and open source. It is not made by Telegram.
WizardLicense=Free software
LicenseLabel=What you may do with it, and with its source code.
LicenseLabel3=TeleLink is free software under the GNU General Public License, version 3. You may use it, share it and change it.
WizardSelectDir=Choose a folder
SelectDirDesc=Where should TeleLink go?
SelectDirLabel3=TeleLink goes into this folder. It belongs to your Windows account, so no administrator is needed.
WizardSelectTasks=Desktop icon
SelectTasksDesc=Do you want an icon on the desktop?
SelectTasksLabel2=TeleLink is always in the Start menu. Tick this to have it on the desktop too.
WizardReady=Ready to install
ReadyLabel1=Everything Setup adds to this PC
ReadyLabel2a=This is all that is added, and why. Click Install to go ahead, or Back to change something.
ReadyLabel2b=This is all that is added, and why. Click Install to go ahead, or Back to change something.
InstallingLabel=TeleLink is being put onto this PC. This takes a few seconds.
FinishedHeadingLabel=TeleLink is ready
ClickFinish=
FinishedLabelNoIcons=It is in your Start menu from now on.
FinishedLabel=It is in your Start menu from now on.

[Tasks]
Name: desktop; Description: "An icon on the desktop"; Flags: unchecked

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
; For the pages of Setup only, never copied onto the PC.
Source: "art\*.png"; Excludes: "side*,small*"; Flags: dontcopy

[Icons]
; The same name the notifications use, so that Windows sees one app.
Name: "{autoprograms}\{#Name}"; Filename: "{app}\telelink.exe"; AppUserModelID: "app.telelink"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\telelink.exe"; AppUserModelID: "app.telelink"; Tasks: desktop

[Run]
Filename: "{app}\telelink.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent
; An update from inside the app is silent, and the app comes back by itself.
Filename: "{app}\telelink.exe"; Flags: nowait; Check: FromApp

[Registry]
; Written by the app itself for its notifications.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\app.telelink"; Flags: dontcreatekey uninsdeletekey

[Code]
const
  Soft = $D6DFD2;   // These colours are written blue, green, red.
  Faint = $B4B79C;
  Rows = 12;
  FirstReady = 6;

var
  Plain, Banner: TArrayOfGraphic;
  BannerShown: Boolean;
  Access: TWizardPage;
  ReadyNote: TNewStaticText;
  Next: TBitmapImage;
  RowIcon: array[0..Rows - 1] of TBitmapImage;
  RowTitle, RowWhy, RowWhere: array[0..Rows - 1] of TNewStaticText;

function Png(const Name: String): TPngImage;
begin
  ExtractTemporaryFile(Name);
  Result := TPngImage.Create;
  Result.LoadFromFile(ExpandConstant('{tmp}\' + Name));
end;

function Background(const Name: String): TArrayOfGraphic;
begin
  SetLength(Result, 3);
  Result[0] := Png(Name + '.png');
  Result[1] := Png(Name + '-150.png');
  Result[2] := Png(Name + '-200.png');
end;

function Picture(Parent: TWinControl; const Name: String; X, Y, W, H: Integer): TBitmapImage;
var
  Size: String;
begin
  if ScaleX(100) >= 190 then Size := '-200'
  else if ScaleX(100) >= 140 then Size := '-150'
  else Size := '';
  Result := TBitmapImage.Create(WizardForm);
  Result.Parent := Parent;
  Result.Stretch := True;
  Result.PngImage := Png(Name + Size + '.png');
  Result.SetBounds(ScaleX(X), ScaleY(Y), ScaleX(W), ScaleY(H));
end;

function Text(Parent: TWinControl; const Words: String; X, Y, W, H: Integer; Color: TColor): TNewStaticText;
begin
  Result := TNewStaticText.Create(WizardForm);
  Result.Parent := Parent;
  Result.AutoSize := False;
  Result.WordWrap := H > 20;
  Result.Caption := Words;
  Result.StyleElements := Result.StyleElements - [seFont];
  Result.Font.Color := Color;
  Result.SetBounds(ScaleX(X), ScaleY(Y), ScaleX(W), ScaleY(H));
end;

// A picture, what it is, a few words next to that, and a line below.
procedure Row(I: Integer; Parent: TWinControl; const Icon, Title, Why, Where: String);
begin
  RowIcon[I] := Picture(Parent, 'icon-' + Icon, 0, 0, 28, 28);
  RowTitle[I] := TNewStaticText.Create(WizardForm);
  RowTitle[I].Parent := Parent;
  RowTitle[I].Caption := Title;
  RowTitle[I].Font.Style := [fsBold];
  RowTitle[I].Left := ScaleX(40);
  RowWhy[I] := Text(Parent, Why, 40, 0, 400, 16, Soft);
  RowWhere[I] := Text(Parent, Where, 40, 0, 476, 16, Faint);
end;

procedure Place(I: Integer; Show: Boolean; Step: Integer; var Y: Integer);
begin
  RowIcon[I].Visible := Show;
  RowTitle[I].Visible := Show;
  RowWhy[I].Visible := Show;
  RowWhere[I].Visible := Show;
  if not Show then Exit;
  RowIcon[I].Top := Y + ScaleY(2);
  RowTitle[I].Top := Y;
  RowWhy[I].Top := Y;
  RowWhy[I].Left := RowTitle[I].Left + RowTitle[I].Width + ScaleX(8);
  RowWhy[I].Width := RowWhy[I].Parent.ClientWidth - RowWhy[I].Left;
  RowWhere[I].Top := Y + ScaleY(16);
  Y := Y + ScaleY(Step);
end;

procedure PlaceReady;
var
  Y: Integer;
begin
  Y := WizardForm.ReadyLabel.Top + WizardForm.ReadyLabel.Height + ScaleY(10);
  RowWhere[FirstReady].Caption := ExpandConstant('{app}');
  Place(FirstReady, True, 37, Y);
  Place(FirstReady + 1, True, 37, Y);
  Place(FirstReady + 2, True, 37, Y);
  Place(FirstReady + 3, WizardIsTaskSelected('desktop'), 37, Y);
  Place(FirstReady + 4, True, 37, Y);
  Place(FirstReady + 5, True, 37, Y);
  ReadyNote.Top := Y + ScaleY(1);
end;

procedure PlaceFinished;
begin
  WizardForm.FinishedLabel.Height := Next.Top - WizardForm.FinishedLabel.Top - ScaleY(8);
  WizardForm.RunList.Top := Next.Top + Next.Height + ScaleY(8);
  WizardForm.RunList.Height := ScaleY(24);
end;

procedure InitializeWizard;
var
  I, Y: Integer;
begin
  Plain := Background('back');
  Banner := Background('banner');

  WizardForm.WelcomeLabel2.Height := ScaleY(48);
  Picture(WizardForm.WelcomePage, 'how', 214, 124, 362, 166);
#if Arch == "x64"
  Text(WizardForm.WelcomePage, 'Before anything is copied, Setup shows what TeleLink uses on this PC, and what goes where.', 218, 302, 354, 32, Soft);
#else
  Text(WizardForm.WelcomePage, 'Before anything is copied, Setup shows what goes where. Voice and video calls do not work on this kind of PC.', 218, 302, 354, 32, Soft);
#endif

  Access := CreateCustomPage(wpLicense, 'What TeleLink uses', 'What it reaches on this PC and on the internet, and when.');
  Row(0, Access.Surface, 'telegram', 'Telegram', 'your messages, files and login go there and nowhere else', 'A call also connects you to the person you talk to.');
  Row(1, Access.Surface, 'github', 'New versions', 'once a day it asks GitHub which one is the newest', 'The question holds nothing about you. You can switch it off in Settings, Updates.');
#if Arch == "x64"
  Row(2, Access.Surface, 'voice', 'Microphone and camera', 'for calls and voice messages', 'Only while you are in a call or recording.');
#else
  Row(2, Access.Surface, 'voice', 'Microphone', 'for voice messages', 'Only while you are recording.');
#endif
  Row(3, Access.Surface, 'files', 'Your files', 'only the ones you choose to send', 'What you save from a chat goes where you say, or into Downloads.');
  Row(4, Access.Surface, 'alerts', 'Notifications', 'for new messages, calls and versions', 'You can switch them off in Settings, or for a single chat.');
  Row(5, Access.Surface, 'robot', 'AI assistants', 'off, until you connect one yourself', 'TeleLink contains no assistant.');
  Y := 0;
  for I := 0 to FirstReady - 1 do
    Place(I, True, 38, Y);
  Text(Access.Surface, 'No ads of its own, no tracking, and the maker of TeleLink receives none of your data.', 0, 232, 516, 16, Soft);

  Picture(WizardForm.SelectDirPage, 'folder', 0, 144, 516, 124);

  Row(FirstReady, WizardForm.ReadyPage, 'app', 'The app', 'with the libraries and licences it needs', '');
  Row(FirstReady + 1, WizardForm.ReadyPage, 'data', 'Your login, chats and settings', 'encrypted, made when you first open it', 'TeleLink in your AppData\Local folder, and the key to it in Windows Credential Manager');
  Row(FirstReady + 2, WizardForm.ReadyPage, 'start', 'Start menu', 'to open TeleLink', 'Start menu, TeleLink');
  Row(FirstReady + 3, WizardForm.ReadyPage, 'desktop', 'Desktop icon', 'to open TeleLink', 'Desktop, TeleLink');
  Row(FirstReady + 4, WizardForm.ReadyPage, 'alerts', 'Name for notifications', 'so that Windows shows who they are from', 'One entry in your own part of the Windows registry');
  Row(FirstReady + 5, WizardForm.ReadyPage, 'remove', 'Uninstaller', 'removes all of this, and asks about your data', 'Windows Settings, Apps, TeleLink');
  ReadyNote := Text(WizardForm.ReadyPage, 'Nothing else: no services, no drivers, no start with Windows, no administrator rights.', 0, 0, 516, 16, Soft);

  Picture(WizardForm.InstallingPage, 'doing', 0, 100, 516, 150);

  // Someone with an earlier version has been through the first steps.
  if WizardForm.PrevAppDir <> '' then
    Next := Picture(WizardForm.FinishedPage, 'again', 214, 112, 362, 186)
  else
    Next := Picture(WizardForm.FinishedPage, 'steps', 214, 112, 362, 196);
  PlaceFinished;
end;

procedure CurPageChanged(Page: Integer);
begin
  if ((Page = wpWelcome) or (Page = wpFinished)) <> BannerShown then
  begin
    BannerShown := not BannerShown;
    if BannerShown then
      WizardSetBackImage(Banner, True, True, 255)
    else
      WizardSetBackImage(Plain, True, True, 255);
  end;
  if Page = wpReady then PlaceReady;
  if Page = wpFinished then PlaceFinished;
end;

function FromApp: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:OPEN|0}') = '1');
end;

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
