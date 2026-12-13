#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#ifndef StageDir
  #define StageDir "..\..\target\release-stage"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\..\..\dist-release"
#endif

[Setup]
AppId={{D6F3E7A1-4B2A-4D7E-9F1A-8E5F3E6D1B02}
AppName=ZOOT
AppVerName=ZOOT {#MyAppVersion}
AppPublisher=OmSonone
AppPublisherURL=https://github.com/OmSonone/ZOOTArknights
AppSupportURL=https://github.com/OmSonone/ZOOTArknights/issues
DefaultDirName={localappdata}\Programs\ZOOT
DefaultGroupName=ZOOT
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=ZOOT-Setup-{#MyAppVersion}-x64
SetupIconFile=zoot.ico
UninstallDisplayIcon={app}\ZOOT.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#StageDir}\ZOOT.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\data\*"; DestDir: "{app}\data"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\ZOOT"; Filename: "{app}\ZOOT.exe"
Name: "{group}\Uninstall ZOOT"; Filename: "{uninstallexe}"
Name: "{autodesktop}\ZOOT"; Filename: "{app}\ZOOT.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\zoot"; ValueType: string; ValueName: ""; ValueData: "URL:ZOOT Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\zoot"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\zoot\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\ZOOT.exe"",0"
Root: HKCU; Subkey: "Software\Classes\zoot\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\ZOOT.exe"" ""%1"""

[Run]
Filename: "{app}\ZOOT.exe"; Description: "{cm:LaunchProgram,ZOOT}"; Flags: nowait postinstall skipifsilent
