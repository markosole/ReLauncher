#ifndef AppVersion
  #error Run run-release.bat to build the installer
#endif

[Setup]
AppId=ba.reflect.ReLauncher
AppName=ReLauncher
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
AppPublisher=Reflect DEV
AppPublisherURL=https://relauncher.reflect.ba/
AppSupportURL=https://github.com/markosole/ReLauncher
DefaultDirName={localappdata}\Programs\ReLauncher
ArchitecturesAllowed=x64compatible
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
UsePreviousAppDir=no
SetupIconFile=..\assets\relauncher.ico
UninstallDisplayIcon={app}\ReLauncher.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no
Uninstallable=not IsAudit
CreateUninstallRegKey=not IsAudit

[Files]
Source: "{#Payload}\ReLauncher.exe"; DestDir: "{app}"
Source: "{#Payload}\NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\ReLauncher"; Filename: "{app}\ReLauncher.exe"; Check: not IsAudit

[Run]
Filename: "{app}\ReLauncher.exe"; Description: "Launch ReLauncher"; Flags: nowait postinstall skipifsilent; Check: not IsAudit

[Code]
function IsAudit(): Boolean;
begin
  Result := ExpandConstant('{param:AUDIT|0}') = '1';
end;

function InitializeSetup(): Boolean;
begin
  if IsAudit then
  begin
    Result := WizardSilent and (ExpandConstant('{param:DIR|}') <> '');
    exit;
  end;
  Result := not CheckForMutexes('Local\ReLauncher.Session');
  if not Result then
    SuppressibleMsgBox('Quit ReLauncher from the system tray and run setup again.', mbInformation, MB_OK, IDOK);
end;

function InitializeUninstall(): Boolean;
begin
  Result := not CheckForMutexes('Local\ReLauncher.Session');
  if not Result then
    SuppressibleMsgBox('Quit ReLauncher from the system tray and try again.', mbInformation, MB_OK, IDOK);
end;
