; RASwitcher installer for Inno Setup 7.1.1.
; Build with:
;   ISCC.exe /DAppVersion=0.1.0 installer\raswitcher.iss
; Optional overrides:
;   /DAppExe=path\to\raswitcher.exe
;   /DAboutHtml=path\to\about.html
;   /DOutputDir=path\to\output

#ifndef AppVersion
  #error "AppVersion must be defined (for example: ISCC.exe /DAppVersion=0.1.0 installer\raswitcher.iss)"
#endif

#ifndef AppExe
  #define AppExe "..\target\release\raswitcher.exe"
#endif

#ifndef AboutHtml
  #define AboutHtml "..\target\about.html"
#endif

#ifndef OutputDir
  #define OutputDir "..\target\installer"
#endif

#define AppName "RASwitcher"
#define AppExeName "raswitcher.exe"
#define AppIdValue "{{D6F8F3E1-9B4C-4F52-8A1E-7C3B2E9D4F10}"
#define AppUserModelId "Rockeyxx.RASwitcher"
#define AppPublisher "Rockeyxx"
#define AppURL "https://github.com/Rockeyxx/rust-account-switcher"

[Setup]
AppId={#AppIdValue}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={localappdata}\Programs\RASwitcher
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19045
OutputDir={#OutputDir}
OutputBaseFilename=RASwitcher-{#AppVersion}-setup
SetupIconFile=..\crates\app\assets\raswitcher.ico
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#AppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; We ask the app to quit via --quit / --uninstall and wait up to 3 minutes ourselves.
CloseApplications=no
RestartApplications=no

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion
Source: "{#AboutHtml}"; DestDir: "{app}"; DestName: "about.html"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; AppUserModelID: "{#AppUserModelId}"

[Registry]
Root: HKCU; Subkey: "Software\Classes\raswitcher"; ValueType: string; ValueName: ""; ValueData: "URL:RASwitcher Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\raswitcher"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\raswitcher\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"",0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\raswitcher\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --link ""%1"""; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Open {#AppName}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#AppExeName}"; Flags: nowait; Check: IsUpdateMode

[Code]
const
  QuitWaitTimeoutMs = 180000;
  QuitPollIntervalMs = 500;
  BusyMessage = 'RASwitcher is still busy. Close it and try again.';
  AttrDirectory = $10;
  AttrReparsePoint = $400;

function IsUpdateMode: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

function IsAppRunningInSession: Boolean;
var
  PowerShell: string;
  Script: string;
  ResultCode: Integer;
begin
  PowerShell := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
  Script :=
    '-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command ' +
    '"$s = (Get-Process -Id $PID).SessionId; ' +
    'if (Get-Process -Name ''raswitcher'' -ErrorAction SilentlyContinue | ' +
    'Where-Object { $_.SessionId -eq $s }) { exit 0 } else { exit 1 }"';
  Result := Exec(PowerShell, Script, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) and (ResultCode = 0);
end;

function WaitForAppToExit(const TimeoutMs: Integer): Boolean;
var
  Waited: Integer;
begin
  Waited := 0;
  while IsAppRunningInSession do
  begin
    if Waited >= TimeoutMs then
    begin
      Result := False;
      Exit;
    end;
    Sleep(QuitPollIntervalMs);
    Waited := Waited + QuitPollIntervalMs;
  end;
  Result := True;
end;

function StopAppWithOption(const Option: string; const OnlyIfRunning: Boolean): Boolean;
var
  ExePath: string;
  ResultCode: Integer;
begin
  ExePath := ExpandConstant('{app}\{#AppExeName}');
  if OnlyIfRunning and (not IsAppRunningInSession) then
  begin
    Result := True;
    Exit;
  end;

  if FileExists(ExePath) then
    Exec(ExePath, Option, '', SW_HIDE, ewNoWait, ResultCode);

  Result := WaitForAppToExit(QuitWaitTimeoutMs);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  NeedsRestart := False;
  if not StopAppWithOption('--quit', True) then
    Result := BusyMessage
  else
    Result := '';
end;

function InitializeUninstall: Boolean;
begin
  if not StopAppWithOption('--uninstall', False) then
  begin
    SuppressibleMsgBox(BusyMessage, mbError, MB_OK, IDOK);
    Result := False;
    Exit;
  end;
  Result := True;
end;

function IsReparsePoint(const Path: string): Boolean;
var
  FindRec: TFindRec;
begin
  Result := False;
  if FindFirst(Path, FindRec) then
  begin
    try
      Result := (FindRec.Attributes and AttrReparsePoint) <> 0;
    finally
      FindClose(FindRec);
    end;
  end;
end;

procedure DeleteTreeNoFollow(const Dir: string);
var
  FindRec: TFindRec;
  ItemPath: string;
begin
  if not DirExists(Dir) then
    Exit;

  // Never follow a link or junction out of the data folder.
  if IsReparsePoint(Dir) then
  begin
    RemoveDir(Dir);
    Exit;
  end;

  if FindFirst(AddBackslash(Dir) + '*', FindRec) then
  begin
    try
      repeat
        if (FindRec.Name <> '.') and (FindRec.Name <> '..') then
        begin
          ItemPath := AddBackslash(Dir) + FindRec.Name;
          if (FindRec.Attributes and AttrReparsePoint) <> 0 then
          begin
            if (FindRec.Attributes and AttrDirectory) <> 0 then
              RemoveDir(ItemPath)
            else
              DeleteFile(ItemPath);
          end
          else if (FindRec.Attributes and AttrDirectory) <> 0 then
          begin
            DeleteTreeNoFollow(ItemPath);
          end
          else
          begin
            DeleteFile(ItemPath);
          end;
        end;
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;

  RemoveDir(Dir);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: string;
  Question: string;
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;

  DataDir := RemoveBackslashUnlessRoot(ExpandConstant('{localappdata}\RASwitcher'));
  if not DirExists(DataDir) then
    Exit;

  Question :=
    'Delete your saved accounts and settings in ' + DataDir + '?' + #13#10 + #13#10 +
    'Choose No to keep them for a future install.';

  // No is the default, and a silent uninstall never deletes the data folder.
  if SuppressibleMsgBox(Question, mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
    DeleteTreeNoFollow(DataDir);
end;
