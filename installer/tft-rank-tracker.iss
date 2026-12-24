; TFT Rank Tracker Overlay installer (Inno Setup 6). Per user, no admin rights.
; Build:  powershell -File installer\build.ps1
; Output: installer\Output\TFTRankTrackerOverlay-Setup-<version>.exe
;
; Settings live in %APPDATA%\TFT Rank Tracker. Upgrades never touch them; uninstall asks.
; The installed exe is named TFTRankTracker.exe (the build is tft-rank-tracker.exe), so Setup only ever closes the
; installed copy, never a development build.

#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif
#ifndef ExePath
  #define ExePath "..\target\release\tft-rank-tracker.exe"
#endif

#define MyAppName "TFT Rank Tracker Overlay"
#define MyAppExeName "TFTRankTracker.exe"

[Setup]
AppId={{CCEDDED5-5825-440A-BADB-6BD8C1728096}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=Kurohiko
AppPublisherURL=https://kurohiko.id
DefaultDirName={autopf}\TFTRankTracker
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ShowLanguageDialog=yes
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
OutputDir=Output
OutputBaseFilename=TFTRankTrackerOverlay-Setup-{#MyAppVersion}
WizardStyle=modern
WizardImageFile=art\side-100.png,art\side-125.png,art\side-150.png,art\side-175.png,art\side-200.png,art\side-250.png,art\side-300.png
WizardSmallImageFile=art\small-100.png,art\small-125.png,art\small-150.png,art\small-175.png,art\small-200.png,art\small-250.png,art\small-300.png
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\ui\ikon.ico
VersionInfoVersion={#MyAppVersion}
VersionInfoCompany=Kurohiko
VersionInfoProductName={#MyAppName}
VersionInfoDescription={#MyAppName} Setup
VersionInfoCopyright=Copyright (c) 2026 Kurohiko

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "indonesian"; MessagesFile: "Indonesian.isl"

[Messages]
english.FinishedHeadingLabel=All set
indonesian.FinishedHeadingLabel=Selesai terpasang
english.FinishedLabelNoIcons=[name] is installed.
indonesian.FinishedLabelNoIcons=[name] sudah terpasang.
english.FinishedLabel=[name] is installed. Open it from the Start menu any time.
indonesian.FinishedLabel=[name] sudah terpasang. Buka kapan saja dari menu Start.

[CustomMessages]
english.DesktopIcon=Create a &desktop shortcut
indonesian.DesktopIcon=Buat pintasan di &desktop
english.StillRunning=TFT Rank Tracker Overlay is still running and could not be closed. Quit it from the tray icon, then run Setup again.
indonesian.StillRunning=TFT Rank Tracker Overlay masih jalan dan tidak bisa ditutup. Keluar dari ikon di tray, lalu jalankan Setup lagi.
english.DeleteData=Also delete your settings (Riot ID and API key)?
indonesian.DeleteData=Hapus juga pengaturan (Riot ID dan API key)?

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked

[Files]
; Link buttons of the last page (<name>-<lang>-<scale>.png). First in the solid archive: reading them does not unpack the exe.
Source: "art\*-??-???.png"; Flags: dontcopy
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent
; Silent install started by the app itself (/UPDATE): open the app again afterwards.
Filename: "{app}\{#MyAppExeName}"; Flags: nowait; Check: IsUpdateRun

[UninstallDelete]
; Setup files left by the in-app updater.
Type: files; Name: "{%TEMP}\TFTRankTrackerOverlay-Setup-*.exe"

[Code]
{ True when one of the parameters is /UPDATE (any case). }
function IsUpdateRun: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/UPDATE') = 0 then Result := True;
end;

{ Last page: four link buttons at the bottom of the text column. A link opens only when its button is
  pressed. A silent run (the in-app updater) has no pages. }
const
  BtnGap = 5;
var
  FirstTop: Integer;

procedure OpenLink(Sender: TObject);
var
  Url: String;
  Code: Integer;
begin
  case TComponent(Sender).Tag of
    0: Url := 'https://kurohiko.id';
    1: Url := 'https://saweria.co/Kurohiko';
    2: Url := 'https://ko-fi.com/kurohikoid';
  else
    Url := 'https://kurohikotopup.com';
  end;
  { As the original user: the browser must not get admin rights from an elevated Setup. }
  ShellExecAsOriginalUser('open', Url, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function ScaleTag: String;
begin
  if ScaleX(100) <= 100 then Result := '100'
  else if ScaleX(100) <= 150 then Result := '150'
  else if ScaleX(100) <= 200 then Result := '200'
  else Result := '300';
end;

procedure AddLink(Index: Integer; const Name, Text: String);
var
  Btn: TBitmapButton;
  Png, Lang: String;
  W, H: Integer;
begin
  if ActiveLanguage = 'indonesian' then Lang := 'id' else Lang := 'en';
  Png := Name + '-' + Lang + '-' + ScaleTag + '.png';
  ExtractTemporaryFile(Png);
  { The picture sits inside a 2 px focus border on every side. }
  W := WizardForm.FinishedPage.Width - WizardForm.FinishedLabel.Left - ScaleX(16) + ScaleX(4);
  H := (W - ScaleX(4)) * 46 div 440 + ScaleY(4);
  Btn := TBitmapButton.Create(WizardForm);
  Btn.Parent := WizardForm.FinishedPage;
  Btn.Caption := Text;
  Btn.Hint := Text;
  Btn.PngImage.LoadFromFile(ExpandConstant('{tmp}\') + Png);
  Btn.Stretch := True;
  Btn.SetBounds(WizardForm.FinishedLabel.Left - ScaleX(2),
    WizardForm.FinishedPage.Height - ScaleY(8) - (4 - Index) * H - (3 - Index) * ScaleY(BtnGap), W, H);
  Btn.Cursor := crHand;
  Btn.Tag := Index;
  Btn.OnClick := @OpenLink;
  if Index = 0 then FirstTop := Btn.Top;
end;

procedure InitializeWizard;
begin
  if WizardSilent then Exit;
  AddLink(0, 'situs', 'kurohiko.id');
  AddLink(1, 'saweria', 'saweria.co/Kurohiko');
  AddLink(2, 'kofi', 'ko-fi.com/kurohikoid');
  AddLink(3, 'topup', 'kurohikotopup.com');
end;

{ The "Launch" list is a window and would paint over the buttons: it ends above them. }
procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpFinished) and (FirstTop > 0) then
    WizardForm.RunList.Height := FirstTop - ScaleY(4) - WizardForm.RunList.Top;
end;

{ The app starts in this language until the user picks one inside the app. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Dir, Lang: String;
begin
  if (CurStep <> ssPostInstall) or IsUpdateRun then Exit;
  Dir := ExpandConstant('{userappdata}\TFT Rank Tracker');
  if ActiveLanguage = 'indonesian' then Lang := 'id' else Lang := 'en';
  if ForceDirectories(Dir) then SaveStringToFile(Dir + '\install-lang.txt', Lang, False);
end;

procedure Kill(const Args: String);
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), Args, '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ True while a TFTRankTracker.exe is running (any user, including one started as administrator). }
function StillRunning: Boolean;
var
  Res: TExecOutput;
  Code, I: Integer;
begin
  Result := False;
  if not ExecAndCaptureOutput(ExpandConstant('{sys}\tasklist.exe'),
    '/FI "IMAGENAME eq {#MyAppExeName}" /FO CSV /NH', '', SW_HIDE, ewWaitUntilTerminated, Code, Res) then
    Exit;
  for I := 0 to GetArrayLength(Res.StdOut) - 1 do
    if Pos('"{#MyAppExeName}"', Res.StdOut[I]) = 1 then Result := True;
end;

{ Closes the tray app. The window's close button only hides it, so there is nothing to ask politely. }
procedure StopApp;
begin
  if not StillRunning then Exit;
  Kill('/F /IM {#MyAppExeName}');
  Sleep(800);
end;

{ A copy started as administrator cannot be closed from here: stop before any file is replaced. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopApp;
  if StillRunning then Result := CustomMessage('StillRunning') else Result := '';
end;

{ Only what the app writes in its data folder, never the whole folder. }
procedure DeleteData;
var
  Dir: String;
begin
  Dir := ExpandConstant('{userappdata}\TFT Rank Tracker');
  DeleteFile(Dir + '\config.json');
  DeleteFile(Dir + '\config.json.tmp');
  DeleteFile(Dir + '\config-rusak.json');
  DeleteFile(Dir + '\kuro-stats.json');
  DeleteFile(Dir + '\kuro-stats.json.tmp');
  DeleteFile(Dir + '\crash.log');
  DeleteFile(Dir + '\install-lang.txt');
  RemoveDir(Dir);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    StopApp;
  if CurUninstallStep = usPostUninstall then
  begin
    { Silent uninstall keeps the data without asking (MB_DEFBUTTON2 = No). }
    if not UninstallSilent and (SuppressibleMsgBox(CustomMessage('DeleteData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
      DeleteData;
  end;
end;
