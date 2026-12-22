; RASwitcher installer for Inno Setup 7.1.1.
; Build with:
;   ISCC.exe /DAppVersion=0.1.0 installer\raswitcher.iss
; Optional overrides:
;   /DAppExe=path\to\raswitcher.exe
;   /DAboutHtml=path\to\about.html
;   /DOutputDir=path\to\output
;   /DQuitWaitTimeoutMs=180000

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

#ifndef QuitWaitTimeoutMs
  #define QuitWaitTimeoutMs 180000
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
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE"; Flags: ignoreversion
Source: "..\NOTICE.md"; DestDir: "{app}"; DestName: "NOTICE.md"; Flags: ignoreversion
Source: "..\crates\app\assets\fonts\Archivo-OFL.txt"; DestDir: "{app}"; DestName: "Archivo-OFL.txt"; Flags: ignoreversion
Source: "..\crates\app\assets\fonts\Doto-OFL.txt"; DestDir: "{app}"; DestName: "Doto-OFL.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; AppUserModelID: "{#AppUserModelId}"

[Registry]
Root: HKCU; Subkey: "Software\Classes\raswitcher"; ValueType: string; ValueName: ""; ValueData: "URL:RASwitcher Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\raswitcher"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\raswitcher\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"",0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\raswitcher\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" --link ""%1"""; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Open {#AppName}"; Flags: nowait postinstall skipifsilent; Check: not IsUpdateMode
Filename: "{app}\{#AppExeName}"; Flags: nowait; Check: IsUpdateMode

[Code]
const
  QuitWaitTimeoutMs = {#QuitWaitTimeoutMs};
  QuitPollIntervalMs = 200;
  BusyMessage = 'RASwitcher is still busy. Close it and try again.';
  AttrDirectory = $10;
  AttrReparsePoint = $400;

function GetTickCount64: Int64;
  external 'GetTickCount64@kernel32.dll stdcall';

function IsUpdateMode: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

function IsAppRunning(const ExePath: string): Boolean;
var
  Stream: TFileStream;
begin
  if not FileExists(ExePath) then
  begin
    Result := False;
    Exit;
  end;

  try
    // Windows refuses exclusive write access while the executable runs, including in other sessions.
    Stream := TFileStream.Create(ExePath, fmOpenReadWrite or fmShareExclusive);
    try
      Result := False;
    finally
      Stream.Free;
    end;
  except
    // Treat any failure to lock the file as still running so we never overwrite or remove a live app.
    Result := True;
  end;
end;

function WaitForAppToExit(const ExePath: string; const TimeoutMs: Int64): Boolean;
var
  StartTick: Int64;
begin
  StartTick := GetTickCount64;
  while IsAppRunning(ExePath) do
  begin
    if (GetTickCount64 - StartTick) >= TimeoutMs then
    begin
      Result := False;
      Exit;
    end;
    Sleep(QuitPollIntervalMs);
  end;
  Result := True;
end;

function StopAppWithOption(const Option: string; const OnlyIfRunning: Boolean): Boolean;
var
  ExePath: string;
  ResultCode: Integer;
begin
  ExePath := ExpandConstant('{app}\{#AppExeName}');
  if OnlyIfRunning and (not IsAppRunning(ExePath)) then
  begin
    Result := True;
    Exit;
  end;

  if FileExists(ExePath) then
    Exec(ExePath, Option, '', SW_HIDE, ewNoWait, ResultCode);

  Result := WaitForAppToExit(ExePath, QuitWaitTimeoutMs);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  NeedsRestart := False;
  if not StopAppWithOption('--quit', True) then
    Result := BusyMessage
  else
    Result := '';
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
  if CurUninstallStep = usAppMutexCheck then
  begin
    // Runs after the user confirms "Are you sure?", before any file or registry key is removed.
    if not StopAppWithOption('--uninstall', False) then
    begin
      if not UninstallSilent then
        MsgBox(BusyMessage, mbError, MB_OK);
      Abort;
    end;
    Exit;
  end;

  if CurUninstallStep <> usPostUninstall then
    Exit;

  // A silent uninstall (including /SILENT without /SUPPRESSMSGBOXES) never asks or deletes saved data.
  if UninstallSilent then
    Exit;

  DataDir := RemoveBackslashUnlessRoot(ExpandConstant('{localappdata}\RASwitcher'));
  if not DirExists(DataDir) then
    Exit;

  Question :=
    'Delete your saved accounts and settings in ' + DataDir + '?' + #13#10 + #13#10 +
    'Choose No to keep them for a future install.';

  if MsgBox(Question, mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    DeleteTreeNoFollow(DataDir);
end;
