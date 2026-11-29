[Setup]
AppId=io.github.Jarvis095.GitDesk
AppName=GitDesk
AppVersion={#AppVersion}
AppPublisher=Jarvis095
AppPublisherURL=https://github.com/Jarvis095/GitDesk
DefaultDirName={localappdata}\Programs\GitDesk
PrivilegesRequired=lowest
ArchitecturesAllowed={#InstallArch}
ArchitecturesInstallIn64BitMode={#InstallArch}
DisableProgramGroupPage=yes
DisableWelcomePage=no
WizardStyle=modern
SetupIconFile=..\assets\gitdesk.ico
UninstallDisplayIcon={app}\gitdesk.exe
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=gitdesk-windows-{#AssetArch}-setup
Compression=lzma2
SolidCompression=yes
; The install folder goes on the user's PATH, for the gitdesk command.
ChangesEnvironment=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\assets\fonts\*-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\target\ThirdPartyNotices.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\GitDesk"; Filename: "{app}\gitdesk.exe"; AppUserModelID: "io.github.Jarvis095.GitDesk"
Name: "{userdesktop}\GitDesk"; Filename: "{app}\gitdesk.exe"; Tasks: desktopicon; AppUserModelID: "io.github.Jarvis095.GitDesk"

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: NeedsAddPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\gitdesk.exe"; Description: "Open GitDesk"; Flags: nowait postinstall skipifsilent

[Code]
{ Whether Folder is missing from the user's PATH. }
function NeedsAddPath(Folder: string): Boolean;
var
  Paths: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths) then
    Result := True
  else
    Result := Pos(';' + Uppercase(Folder) + ';', ';' + Uppercase(Paths) + ';') = 0;
end;

{ Takes the install folder back off the user's PATH. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Paths, Folder: string;
  At: Integer;
begin
  if CurUninstallStep <> usPostUninstall then
    exit;
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths) then
    exit;
  Folder := ExpandConstant('{app}');
  { Found in ';' + Paths + ';', At is where Folder starts in Paths itself. }
  At := Pos(';' + Uppercase(Folder) + ';', ';' + Uppercase(Paths) + ';');
  if At = 0 then
    exit;
  if At > 1 then
    Delete(Paths, At - 1, Length(Folder) + 1)
  else
    Delete(Paths, 1, Length(Folder) + 1);
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Paths);
end;
