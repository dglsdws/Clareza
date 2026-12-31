; Windows installer. Built by `cargo xtask pack`, which passes the version and
; the folders. It installs for the current user, without an administrator
; password, and is also the way to update: it runs over the installed version.

#ifndef AppVersion
  #error Use: cargo xtask pack
#endif
; Never change: it is how a new version finds the installed one.
#define Guid "D4BD2BFB-E35D-4ACA-9E8E-186091F57D55"
#define App "clareza-app.exe"
#define Tool "clareza.exe"

[Setup]
AppId={{{#Guid}}
AppName={#Brand}
AppVersion={#AppVersion}
AppVerName={#Brand} {#AppVersion}
VersionInfoVersion={#NumericVersion}
VersionInfoDescription={#Brand}
; Without the version in the folder: AI programs keep the path of clareza.exe.
DefaultDirName={autopf}\{#Brand}
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Windows would close the window without asking about unsaved changes. The code
; below asks the person to close it.
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes
SetupIconFile=..\images\clareza\clareza-icon.ico
UninstallDisplayIcon={app}\{#App}
UninstallDisplayName={#Brand}
WizardStyle=modern
ShowLanguageDialog=auto
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename={#Brand}-{#AppVersion}-windows-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
en.Session={#Brand} session
en.Model=IFC model
en.AppOpen={#Brand} is open.%n%nSave your work, close it and click Retry.
en.ToolOpen=An AI program is using {#Brand} (MCP).%n%nClose that program and click Retry.
en.StillOpen={#Brand} is still open. Close it and run the installer again.
en.LeaveTitle=Your files in {#Brand}
en.LeaveText=These stay on the computer, in case you install it again. Check what you want to delete too. It can't be undone.
en.LeaveSettings=Settings
en.LeaveScripts=Scripts and extensions, including the ones you made
en.Older=Version %1, newer than this one, is already installed.%n%nInstall version %2 anyway?
ptbr.Session=Sessão do {#Brand}
ptbr.Model=Modelo IFC
ptbr.AppOpen=O {#Brand} está aberto.%n%nSalve seu trabalho, feche o programa e clique em Repetir.
ptbr.ToolOpen=Um programa de IA está usando o {#Brand} (MCP).%n%nFeche esse programa e clique em Repetir.
ptbr.StillOpen=O {#Brand} continua aberto. Feche o programa e execute o instalador de novo.
ptbr.LeaveTitle=Os seus arquivos no {#Brand}
ptbr.LeaveText=Estes ficam no computador, caso você instale de novo. Marque o que quer apagar também. Não dá para desfazer.
ptbr.LeaveSettings=Configurações
ptbr.LeaveScripts=Scripts e extensões, inclusive os que você criou
ptbr.Older=A versão %1, mais nova que esta, já está instalada.%n%nInstalar a versão %2 mesmo assim?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BinDir}\{#App}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\{#Tool}"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: SetToolAside
Source: "{#License}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#ThirdParty}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Brand}"; Filename: "{app}\{#App}"
Name: "{autodesktop}\{#Brand}"; Filename: "{app}\{#App}"; Tasks: desktopicon

[Registry]
; Sessions open in Clareza. For models it only appears in "Open with": the
; person may already have a program for them.
Root: HKA; Subkey: "Software\Classes\.clz"; ValueType: string; ValueData: "Clareza.Session"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.clz\OpenWithProgids"; ValueType: string; ValueName: "Clareza.Session"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\Clareza.Session"; ValueType: string; ValueData: "{cm:Session}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Clareza.Session\DefaultIcon"; ValueType: string; ValueData: "{app}\{#App},0"
Root: HKA; Subkey: "Software\Classes\Clareza.Session\shell\open\command"; ValueType: string; ValueData: """{app}\{#App}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Clareza.Model"; ValueType: string; ValueData: "{cm:Model}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Clareza.Model\DefaultIcon"; ValueType: string; ValueData: "{app}\{#App},0"
Root: HKA; Subkey: "Software\Classes\Clareza.Model\shell\open\command"; ValueType: string; ValueData: """{app}\{#App}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.ifc"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.ifc\OpenWithProgids"; ValueType: string; ValueName: "Clareza.Model"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.ifczip"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.ifczip\OpenWithProgids"; ValueType: string; ValueName: "Clareza.Model"; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
Filename: "{app}\{#App}"; Description: "{cm:LaunchProgram,{#Brand}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\clareza-old-*.exe"

[Code]
{ An open program does not let its own file be written. }
function InUse(Name: String): Boolean;
var
  F: TFileStream;
begin
  Result := False;
  if not FileExists(Name) then
    Exit;
  try
    F := TFileStream.Create(Name, fmOpenReadWrite or fmShareExclusive);
    F.Free;
  except
    Result := True;
  end;
end;

{ Asks to close the program until it is closed. False: the person gave up. }
function WaitClosed(Name, Text: String): Boolean;
begin
  Result := True;
  while Result and InUse(Name) do
    Result := SuppressibleMsgBox(Text, mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

function InitializeSetup: Boolean;
var
  Installed, Numbers: String;
  Old, New: Int64;
begin
  Result := True;
  if RegQueryStringValue(HKA, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#Guid}}_is1', 'DisplayVersion', Installed) then
  begin
    { "1.2.0-rc1" is compared as "1.2.0". }
    Numbers := Installed;
    if Pos('-', Numbers) > 0 then
      Numbers := Copy(Numbers, 1, Pos('-', Numbers) - 1);
    if StrToVersion(Numbers, Old) and StrToVersion('{#NumericVersion}', New)
      and (ComparePackedVersion(Old, New) > 0) then
      Result := SuppressibleMsgBox(FmtMessage(CustomMessage('Older'), [Installed, '{#AppVersion}']), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not WaitClosed(ExpandConstant('{app}\{#App}'), CustomMessage('AppOpen')) then
    Result := CustomMessage('StillOpen');
end;

{ An AI program may be using this one, with no window to close. Windows lets it
  be renamed: the AI program goes on with the old one until it restarts, and
  the next installation deletes it. }
procedure SetToolAside;
var
  Tool: String;
  N: Integer;
begin
  DelTree(ExpandConstant('{app}\clareza-old-*.exe'), False, True, False);
  Tool := ExpandConstant('{app}\{#Tool}');
  if not InUse(Tool) then
    Exit;
  N := 1;
  while FileExists(ExpandConstant('{app}\clareza-old-') + IntToStr(N) + '.exe') do
    N := N + 1;
  RenameFile(Tool, ExpandConstant('{app}\clareza-old-') + IntToStr(N) + '.exe');
end;

function InitializeUninstall: Boolean;
begin
  Result := WaitClosed(ExpandConstant('{app}\{#App}'), CustomMessage('AppOpen'))
    and WaitClosed(ExpandConstant('{app}\{#Tool}'), CustomMessage('ToolOpen'));
end;

var
  DropSettings, DropScripts: Boolean;

function SettingsDir: String;
begin
  Result := ExpandConstant('{userappdata}\clareza');
end;

function ScriptsDir: String;
begin
  Result := GetEnv('USERPROFILE');
  if Result <> '' then
    Result := AddBackslash(Result) + '.clareza';
end;

function AddChoice(Form: TSetupForm; Name: String; Top: Integer; Shown: Boolean): TNewCheckBox;
begin
  Result := TNewCheckBox.Create(Form);
  Result.Parent := Form;
  Result.Left := ScaleX(16);
  Result.Top := Top;
  Result.Width := Form.ClientWidth - ScaleX(32);
  Result.Height := ScaleY(20);
  Result.Caption := CustomMessage(Name);
  Result.Checked := False;
  Result.Visible := Shown;
end;

{ What the person made stays, unless they check it here. A silent uninstall
  asks nothing and keeps everything. }
procedure AskWhatToDrop;
var
  Form: TSetupForm;
  Text: TNewStaticText;
  Settings, Scripts: TNewCheckBox;
  Button: TNewButton;
  Top: Integer;
begin
  if UninstallSilent or not (DirExists(SettingsDir) or DirExists(ScriptsDir)) then
    Exit;
  Form := CreateCustomForm(ScaleX(400), ScaleY(170), False, True);
  try
    Form.Caption := CustomMessage('LeaveTitle');
    Text := TNewStaticText.Create(Form);
    Text.Parent := Form;
    Text.Left := ScaleX(16);
    Text.Top := ScaleY(16);
    Text.Width := Form.ClientWidth - ScaleX(32);
    Text.WordWrap := True;
    Text.AutoSize := True;
    Text.Caption := CustomMessage('LeaveText');
    Text.AdjustHeight;

    Top := Text.Top + Text.Height + ScaleY(12);
    Settings := AddChoice(Form, 'LeaveSettings', Top, DirExists(SettingsDir));
    if Settings.Visible then
      Top := Top + ScaleY(26);
    Scripts := AddChoice(Form, 'LeaveScripts', Top, DirExists(ScriptsDir));

    Button := TNewButton.Create(Form);
    Button.Parent := Form;
    Button.Caption := SetupMessage(msgButtonOK);
    Button.Width := Form.CalculateButtonWidth([Button.Caption]);
    Button.Height := ScaleY(23);
    Button.Left := Form.ClientWidth - Button.Width - ScaleX(16);
    Button.Top := Form.ClientHeight - Button.Height - ScaleY(12);
    Button.ModalResult := mrOk;
    Button.Default := True;

    { Closing the window without the button keeps everything. }
    if Form.ShowModal() = mrOk then
    begin
      DropSettings := Settings.Visible and Settings.Checked;
      DropScripts := Scripts.Visible and Scripts.Checked;
    end;
  finally
    Form.Free();
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    AskWhatToDrop;
  if CurUninstallStep = usPostUninstall then
  begin
    { A shortcut to another folder is removed, not what is in that folder. }
    if DropSettings then
      DelTree(SettingsDir, True, True, True);
    if DropScripts and (ScriptsDir <> '') then
      DelTree(ScriptsDir, True, True, True);
  end;
end;
