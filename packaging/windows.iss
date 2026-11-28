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

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\assets\InstrumentSans-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\target\ThirdPartyNotices.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\GitDesk"; Filename: "{app}\gitdesk.exe"; AppUserModelID: "io.github.Jarvis095.GitDesk"
Name: "{userdesktop}\GitDesk"; Filename: "{app}\gitdesk.exe"; Tasks: desktopicon; AppUserModelID: "io.github.Jarvis095.GitDesk"

[Run]
Filename: "{app}\gitdesk.exe"; Description: "Open GitDesk"; Flags: nowait postinstall skipifsilent
