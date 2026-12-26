; mittens installer, for Inno Setup 6.3 or newer (https://jrsoftware.org/isinfo.php).
;
; Build it with scripts\build-installer.ps1, or by hand:
;   cargo build --release
;   ISCC.exe installer\mittens.iss /DAppVersion=0.1.0
; The result is target\installer\mittens-setup-<version>.exe.
;
; What it does, in the order the user sees it:
;   - installs for the current user only (no admin, no UAC) in
;     %LOCALAPPDATA%\Programs\mittens;
;   - shell picker: which shell the first config file will name (skipped when a
;     config file already exists, because that file is the user's);
;   - optional: add mittens to the user's PATH, "Open mittens here" to the menu of
;     folders, a desktop icon, Microsoft's faster ConPTY, and zsh through MSYS2 (the
;     last two need the internet and are off by default; nothing else in this
;     installer touches the network).
;
; It has no telemetry, no update check and no "send anonymous data" page. See
; docs\privacy.md and docs\installer.md.
;
; Silent install:
;   mittens-setup-0.1.0.exe /VERYSILENT /TASKS="addtopath" /Shell=zsh
; /Shell= takes auto, zsh, bash, fish, gitbash, pwsh, powershell, cmd or wsl.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\mittens.exe"
#endif

[Setup]
AppId={{BEFF4E1C-709E-4956-93EE-1067E6CA8F85}
AppName=mittens
AppVersion={#AppVersion}
AppPublisherURL=https://github.com/adrianfza/mittens
AppSupportURL=https://github.com/adrianfza/mittens/issues
DefaultDirName={autopf}\mittens
DefaultGroupName=mittens
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\target\installer
OutputBaseFilename=mittens-setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\icon\mittens.ico
UninstallDisplayIcon={app}\mittens.exe
ChangesEnvironment=yes

[Messages]
WelcomeLabel2=This installs [name/ver] for your user account only, so it asks for no administrator rights.%n%nmittens sends nothing anywhere: no telemetry, no update check. This installer connects to the internet only for the two optional steps you can tick on the next pages, both off by default.%n%nClose other copies of mittens before you continue.

[Tasks]
Name: "addtopath"; Description: "Add mittens to my &PATH, so typing mittens works in any shell"
Name: "explorermenu"; Description: "Add ""Open mittens &here"" to the right-click menu of folders"
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked
Name: "conpty"; Description: "Download Microsoft's faster ConPTY (about 1 MB from nuget.org, internet needed)"; Flags: unchecked
Name: "zsh"; Description: "Set up zsh: install MSYS2 with winget if it is missing, then zsh with pacman (about 100 MB, internet needed)"; Flags: unchecked; Check: ZshTaskIsUseful

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\scripts\get-conpty.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\*"; DestDir: "{app}\docs"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\mittens"; Filename: "{app}\mittens.exe"
Name: "{autodesktop}\mittens"; Filename: "{app}\mittens.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{code:NewUserPath}"; Tasks: addtopath
; "Open mittens here" (the same entry as mittens --add-explorer-menu, src/explorer.rs).
Root: HKCU; Subkey: "Software\Classes\Directory\shell\mittens"; ValueType: string; ValueData: "Open mittens here"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\mittens"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\mittens.exe"",0"; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\mittens\command"; ValueType: string; ValueData: """{app}\mittens.exe"" --directory ""%V\."""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\mittens"; ValueType: string; ValueData: "Open mittens here"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\mittens"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\mittens.exe"",0"; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\mittens\command"; ValueType: string; ValueData: """{app}\mittens.exe"" --directory ""%V\."""; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\mittens"; ValueType: string; ValueData: "Open mittens here"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\mittens"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\mittens.exe"",0"; Tasks: explorermenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\mittens\command"; ValueType: string; ValueData: """{app}\mittens.exe"" --directory ""%V\."""; Tasks: explorermenu
; Also removed on uninstall when it was added later by the program.
Root: HKCU; Subkey: "Software\Classes\Directory\shell\mittens"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\mittens"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Drive\shell\mittens"; Flags: dontcreatekey uninsdeletekey

[Run]
; 1. The config file, with the chosen shell in it. Never changes an existing file.
Filename: "{app}\mittens.exe"; Parameters: "{code:InitConfigParams}"; Flags: runhidden waituntilterminated; Check: NoConfigYet
; 2. Faster ConPTY (the script puts it in %LOCALAPPDATA%\mittens\conpty).
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\get-conpty.ps1"""; StatusMsg: "Downloading ConPTY from nuget.org..."; Flags: runhidden waituntilterminated; Tasks: conpty
; 3. zsh: MSYS2 first if it is missing, then update and install zsh. If any step
;    fails nothing else is affected: mittens falls back to the next shell it finds.
Filename: "{localappdata}\Microsoft\WindowsApps\winget.exe"; Parameters: "install --id MSYS2.MSYS2 -e --silent --accept-package-agreements --accept-source-agreements"; StatusMsg: "Installing MSYS2 with winget (this can take a few minutes)..."; Flags: runhidden waituntilterminated; Tasks: zsh; Check: WingetIsThereAndMsys2IsNot
Filename: "C:\msys64\usr\bin\bash.exe"; Parameters: "-lc ""pacman -Syu --noconfirm"""; StatusMsg: "Updating MSYS2 (first pass)..."; Flags: runhidden waituntilterminated skipifdoesntexist; Tasks: zsh
Filename: "C:\msys64\usr\bin\bash.exe"; Parameters: "-lc ""pacman -Syu --noconfirm"""; StatusMsg: "Updating MSYS2 (second pass)..."; Flags: runhidden waituntilterminated skipifdoesntexist; Tasks: zsh
Filename: "C:\msys64\usr\bin\bash.exe"; Parameters: "-lc ""pacman -S --needed --noconfirm zsh"""; StatusMsg: "Installing zsh..."; Flags: runhidden waituntilterminated skipifdoesntexist; Tasks: zsh
; Last: offer to start it.
Filename: "{app}\mittens.exe"; Description: "Start mittens"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Caches and the downloaded ConPTY. The config (%APPDATA%\mittens) is yours and stays.
Type: filesandordirs; Name: "{localappdata}\mittens"

[Code]
const
  Msys2Root = 'C:\msys64';

var
  ShellPage: TInputOptionWizardPage;
  ShellIds: array of String;
  ShellTitles: array of String;

{ ---- what is installed (the same places mittens itself looks, src/shell.rs) ---- }

function MsysHas(const Exe: String): Boolean;
begin
  Result := FileExists(Msys2Root + '\usr\bin\' + Exe);
end;

function Msys2IsThere: Boolean;
begin
  Result := MsysHas('pacman.exe');
end;

function WingetPath: String;
begin
  Result := ExpandConstant('{localappdata}\Microsoft\WindowsApps\winget.exe');
end;

function WingetIsThereAndMsys2IsNot: Boolean;
begin
  Result := FileExists(WingetPath) and (not Msys2IsThere);
end;

function ZshTaskIsUseful: Boolean;
begin
  Result := (not MsysHas('zsh.exe')) and (Msys2IsThere or FileExists(WingetPath));
end;

function HasShell(const Id: String): Boolean;
begin
  if Id = 'auto' then
    Result := True
  else if Id = 'zsh' then
    Result := MsysHas('zsh.exe')
  else if Id = 'bash' then
    Result := MsysHas('bash.exe')
  else if Id = 'fish' then
    Result := MsysHas('fish.exe')
  else if Id = 'gitbash' then
    Result := FileExists(ExpandConstant('{commonpf}\Git\bin\bash.exe'))
  else if Id = 'pwsh' then
    Result := (FileSearch('pwsh.exe', GetEnv('PATH')) <> '')
      or FileExists(ExpandConstant('{commonpf}\PowerShell\7\pwsh.exe'))
  else if Id = 'powershell' then
    Result := FileExists(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'))
  else if Id = 'cmd' then
    Result := FileExists(ExpandConstant('{sys}\cmd.exe'))
  else if Id = 'wsl' then
    Result := FileExists(ExpandConstant('{sys}\wsl.exe'))
  else
    Result := False;
end;

{ ---- the shell picker ---- }

procedure AddShell(const Id, Title: String);
var
  N: Integer;
begin
  N := GetArrayLength(ShellIds);
  SetArrayLength(ShellIds, N + 1);
  SetArrayLength(ShellTitles, N + 1);
  ShellIds[N] := Id;
  ShellTitles[N] := Title;
  ShellPage.Add(Title);
end;

function IsKnownShell(const Id: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 0 to GetArrayLength(ShellIds) - 1 do
    if ShellIds[I] = Id then
      Result := True;
end;

function ShellIndex(const Id: String): Integer;
var
  I: Integer;
begin
  Result := 0;
  for I := 0 to GetArrayLength(ShellIds) - 1 do
    if ShellIds[I] = Id then
      Result := I;
end;

function ConfigPath: String;
begin
  Result := ExpandConstant('{userappdata}\mittens\config.toml');
end;

function NoConfigYet: Boolean;
begin
  Result := not FileExists(ConfigPath);
end;

procedure InitializeWizard;
var
  Wanted: String;
begin
  ShellPage := CreateInputOptionPage(wpSelectTasks,
    'Which shell should mittens start?',
    'This is written into your first config file as shell = "...".',
    'You can change it later in %APPDATA%\mittens\config.toml (or open it from the title bar menu). Shells that are not installed are greyed out.',
    True, False);
  AddShell('auto', 'Automatic: the first one installed, in this order: zsh, bash, fish, Git Bash, PowerShell 7, Windows PowerShell, Command Prompt, WSL (recommended)');
  AddShell('zsh', 'zsh (MSYS2)');
  AddShell('bash', 'bash (MSYS2)');
  AddShell('fish', 'fish (MSYS2)');
  AddShell('gitbash', 'Git Bash');
  AddShell('pwsh', 'PowerShell 7');
  AddShell('powershell', 'Windows PowerShell');
  AddShell('cmd', 'Command Prompt');
  AddShell('wsl', 'WSL');

  { /Shell=zsh on the command line chooses it (this is how a silent install picks one). }
  Wanted := ExpandConstant('{param:Shell|auto}');
  if not IsKnownShell(Wanted) then
    Wanted := 'auto';
  ShellPage.SelectedValueIndex := ShellIndex(Wanted);
end;

{ Which choices are possible depends on the tasks ticked on the page before. }
procedure RefreshShellPage;
var
  I: Integer;
  Ok: Boolean;
begin
  for I := 0 to GetArrayLength(ShellIds) - 1 do
  begin
    Ok := HasShell(ShellIds[I])
      or ((ShellIds[I] = 'zsh') and WizardIsTaskSelected('zsh'))
      or ((ShellIds[I] = 'bash') and WizardIsTaskSelected('zsh'));
    ShellPage.CheckListBox.ItemEnabled[I] := Ok;
    if Ok then
      ShellPage.CheckListBox.ItemCaption[I] := ShellTitles[I]
    else
      ShellPage.CheckListBox.ItemCaption[I] := ShellTitles[I] + ' (not installed)';
  end;
  { A greyed-out choice can't stay chosen. }
  I := ShellPage.SelectedValueIndex;
  if I < 0 then
    ShellPage.SelectedValueIndex := 0
  else if not ShellPage.CheckListBox.ItemEnabled[I] then
    ShellPage.SelectedValueIndex := 0;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = ShellPage.ID then
    RefreshShellPage;
end;

{ An existing config file is the user's: the picker has nothing to decide then. }
function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = ShellPage.ID) and FileExists(ConfigPath);
end;

function InitConfigParams(Param: String): String;
var
  I: Integer;
begin
  Result := '--init-config';
  I := ShellPage.SelectedValueIndex;
  if (I > 0) and (I < GetArrayLength(ShellIds)) then
    Result := Result + ' --shell ' + ShellIds[I];
end;

{ ---- PATH (the user's own, HKCU: no admin) ---- }

function NewUserPath(Param: String): String;
var
  Old, App: String;
begin
  App := ExpandConstant('{app}');
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Old) then
    Old := '';
  if Pos(';' + Lowercase(App) + ';', ';' + Lowercase(Old) + ';') > 0 then
    Result := Old
  else if Old = '' then
    Result := App
  else if Copy(Old, Length(Old), 1) = ';' then
    Result := Old + App
  else
    Result := Old + ';' + App;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Old, App: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    App := ExpandConstant('{app}');
    if RegQueryStringValue(HKCU, 'Environment', 'Path', Old) then
    begin
      Old := ';' + Old + ';';
      StringChangeEx(Old, ';' + App + ';', ';', True);
      while Copy(Old, 1, 1) = ';' do
        Delete(Old, 1, 1);
      while Copy(Old, Length(Old), 1) = ';' do
        Delete(Old, Length(Old), 1);
      RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Old);
    end;
  end;
end;
