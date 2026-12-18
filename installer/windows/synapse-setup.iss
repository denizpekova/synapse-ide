[Setup]
AppId={{8F6A2D1E-4C9B-4E7A-9B31-5D8A1C7F2E40}
AppName=Synapse IDE
AppVersion={#MyAppVersion}
AppPublisher=denizpekova
AppPublisherURL=https://github.com/denizpekova/synapse-ide
AppSupportURL=https://github.com/denizpekova/synapse-ide/issues
DefaultDirName={autopf}\Synapse IDE
DefaultGroupName=Synapse IDE
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=Synapse-IDE-Setup-x64
SetupIconFile=..\..\assets\synapse.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\synapse-ide.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\synapse.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Synapse IDE"; Filename: "{app}\synapse-ide.exe"; IconFilename: "{app}\synapse.ico"
Name: "{autodesktop}\Synapse IDE"; Filename: "{app}\synapse-ide.exe"; IconFilename: "{app}\synapse.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\synapse-ide.exe"; Description: "{cm:LaunchProgram,Synapse IDE}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\synapse-ide.exe"; Flags: nowait skipifnotsilent
