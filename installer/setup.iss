; Setup and clean uninstall, for the signed-in user only. Made by package.ps1 with Inno Setup 6.
; package.ps1 gives Version, Architecture (x64 or arm64), Files (what to install) and Out (where Setup.exe goes).

#define Name "Foldlark"
#define Folder "Foldlark"
#define Program "Foldlark.exe"
#define Command "lark.exe"

[Setup]
; Never change the id: Windows and Setup know the installed app by it.
AppId={{0B8E5A5E-6B0C-4E0B-9B7E-3C1D5D0F7A21}
AppName={#Name}
AppVersion={#Version}
AppPublisher={#Name} contributors
AppPublisherURL=https://github.com/GtechGovind/foldlark
AppSupportURL=https://github.com/GtechGovind/foldlark/issues
VersionInfoVersion={#Version}
; The app itself uses this place too, so there is no choice of folder. See backend/system/src/shell/program.rs.
DefaultDirName={userpf}\{#Folder}
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0.17763
#if Architecture == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
; A copy that runs, with or without a window, is asked to end before its program is replaced.
CloseApplications=force
RestartApplications=no
SetupIconFile=..\assets\icons\app.ico
UninstallDisplayIcon={app}\{#Program}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#Out}
OutputBaseFilename={#Folder}-{#Version}-{#Architecture}-setup

[Messages]
ConfirmUninstall=This closes %1, stops copies that still run, and lets folders open in File Explorer again.%n%nRemove %1 from this PC?

[Tasks]
Name: terminal; Description: "Open folders from a terminal with the command ""lark"""

[InstallDelete]
; Plugins of an earlier version that this one does not have any more.
Type: files; Name: "{app}\foldlark-*.exe"

[Files]
; The app itself is the last one. When something stops this halfway, the old one still runs and finds the update again.
Source: "{#Files}\*"; DestDir: "{app}"; Excludes: "\{#Program}"; Flags: ignoreversion
Source: "{#Files}\{#Program}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; The id is the one the app gives itself, so that its windows and a pinned icon belong together.
Name: "{userprograms}\{#Name}"; Filename: "{app}\{#Program}"; AppUserModelID: "{#Folder}"

[Run]
; The command itself knows how to be found, so the zip can do the same. A second time changes nothing.
Filename: "{app}\{#Command}"; Parameters: "--add-to-path"; Flags: runhidden; Tasks: terminal
Filename: "{app}\{#Command}"; Parameters: "--remove-from-path"; Flags: runhidden; Tasks: not terminal
Filename: "{app}\{#Program}"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent
; The app started this setup for an update and has ended meanwhile.
Filename: "{app}\{#Program}"; Flags: nowait; Check: IsUpdate

[UninstallDelete]
; Left by the app when it replaced itself while it ran.
Type: files; Name: "{app}\old-*"
Type: files; Name: "{app}\new"
; A newer zip version may have added plugins of its own.
Type: files; Name: "{app}\foldlark-*.exe"

[Code]
const
  Run = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunSwitch = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';

{ See start_setup in backend/system/src/shell/program.rs. }
function IsUpdate: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    Result := Result or (CompareText(ParamStr(I), '/UPDATE') = 0);
end;

{ HKCU64, because Windows shows a 32-bit program such as this one another place for CLSID. }
function Runs(Key: String): Boolean;
var
  Command: String;
begin
  Result := RegQueryStringValue(HKCU64, 'Software\Classes\' + Key + '\command', '', Command)
    and (Pos(Lowercase('\{#Folder}\{#Program}'), Lowercase(Command)) > 0);
end;

{ Whether anything about folders still starts our program. }
function OpensFolders: Boolean;
begin
  Result := Runs('Directory\shell\open') or Runs('Directory\shell\explore')
    or Runs('Drive\shell\open') or Runs('Drive\shell\explore')
    or Runs('CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow');
end;

{ First the app itself, and the script when the app cannot. Without this, no folder would open any more. }
procedure GiveFoldersBack;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{app}\{#Program}'), '--give-back', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if OpensFolders then
    Exec(ExpandConstant('{cmd}'), ExpandConstant('/c ""{app}\Give folders back to File Explorer.cmd" HKCU"'), '',
      SW_HIDE, ewWaitUntilTerminated, Code);
  if OpensFolders then
  begin
    SuppressibleMsgBox('Folders could not be given back to File Explorer, so nothing was removed.' + #13#10#13#10
      + 'Open {#Name}, choose Settings, then Windows, and switch it off there. Then try again.',
      mbCriticalError, MB_OK, IDOK);
    Abort;
  end;
end;

procedure RemoveStartWithWindows;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU64, Run, '{#Folder}', Command)
    and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Command)) > 0) then
  begin
    RegDeleteValue(HKCU64, Run, '{#Folder}');
    RegDeleteValue(HKCU64, RunSwitch, '{#Folder}');
  end;
end;

{ A folder that is gone must not stay in the list where terminals look for commands. }
procedure RemoveFromTerminals;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{app}\{#Command}'), '--remove-from-path', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ Ends the copies that run from our folder, also the one without a window, and plugins. A copy from elsewhere goes on. }
function EndCopies: Boolean;
var
  Locator, Processes: Variant;
  Path: String;
  I: Integer;
begin
  Result := True;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Processes := Locator.ConnectServer('.', 'root\cimv2')
      .ExecQuery('SELECT * FROM Win32_Process WHERE Name LIKE "foldlark%" OR Name = "{#Command}"');
    for I := 0 to Processes.Count - 1 do
      { Windows does not say where the programs of other users are. }
      if not VarIsNull(Processes.ItemIndex(I).ExecutablePath) then
      begin
        Path := Processes.ItemIndex(I).ExecutablePath;
        if Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Path)) = 1 then
        begin
          Result := False;
          Processes.ItemIndex(I).Terminate();
        end;
      end;
  except
    { One of them ended by itself meanwhile. The next look tells. }
    Result := False;
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Tries: Integer;
begin
  if Step = usUninstall then
  begin
    GiveFoldersBack;
    RemoveStartWithWindows;
    RemoveFromTerminals;
    Tries := 0;
    while not EndCopies and (Tries < 20) do
    begin
      Sleep(250);
      Tries := Tries + 1;
    end;
  end
  else if Step = usPostUninstall then
  begin
    { Windows shows notes from the app under this name. }
    RegDeleteKeyIncludingSubkeys(HKCU64, 'Software\Classes\AppUserModelId\{#Folder}');
    if SuppressibleMsgBox('Remove everything that {#Name} has kept for you too?' + #13#10#13#10
      + 'These are your settings, workspaces, tags, notes and collections, the scripts and add-ons you put in, '
      + 'the undo history and the list of file names.' + #13#10#13#10
      + 'Choose No if you want to install {#Name} again. Your own files stay in any case.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(ExpandConstant('{localappdata}\{#Folder}'), True, True, True);
  end;
end;
