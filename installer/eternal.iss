; Eternal per-user installer.
;
; The installer owns only the application directory. The music library,
; preferences, caches and paired-device records live outside {app} and are not
; touched by install or uninstall.

#ifndef EternalVersion
  #define EternalVersion "0.0.0"
#endif
#ifndef EternalFullVersion
  #define EternalFullVersion EternalVersion
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\Eternal"
#endif

[Setup]
AppId={{7C5E2E72-4B8D-4D4B-9E49-6D1B7E1A3C41}
AppName=Eternal
AppVersion={#EternalVersion}
AppVerName=Eternal {#EternalFullVersion}
AppPublisher=Leak Technologies
DefaultDirName={localappdata}\Eternal
DefaultGroupName=Eternal
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Eternal-{#EternalFullVersion}-windows-x64-setup
SetupIconFile=..\assets\branding\icons\eternal.ico
UninstallDisplayIcon={app}\Eternal.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no
ChangesAssociations=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\Eternal.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\Eternal"; Filename: "{app}\Eternal.exe"
Name: "{autodesktop}\Eternal"; Filename: "{app}\Eternal.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Eternal.exe"; Description: "Open Eternal"; Flags: nowait postinstall skipifsilent
