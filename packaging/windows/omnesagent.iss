; Inno Setup 6 script for OmnesAgent Desktop ADE + Rust Gateway (SPEC-omnes-roadmap-v1 Module 4)
; Build via: packaging\windows\build_installer.ps1

#ifndef AppVersion
  #define AppVersion "0.8.4"
#endif
#ifndef StagingDir
  #define StagingDir "..\..\dist\staging"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{8E9B7C41-3D2A-4F6B-9A15-5C8F2E1D4B70}
AppName=OmnesAgent
AppVersion={#AppVersion}
AppPublisher=OmnesProducts
AppPublisherURL=https://github.com/omnesagent-labs/omnesagent
DefaultDirName={autopf}\OmnesAgent
DefaultGroupName=OmnesAgent
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=OmnesAgent-Setup-v{#AppVersion}-x64
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\OmnesAgent.exe
CloseApplications=yes

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "Запускать OmnesAgent при входе в Windows / Launch on Windows login"; GroupDescription: "Autostart"; Flags: unchecked

[Files]
Source: "{#StagingDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\OmnesAgent"; Filename: "{app}\OmnesAgent.exe"
Name: "{group}\{cm:UninstallProgram,OmnesAgent}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\OmnesAgent"; Filename: "{app}\OmnesAgent.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "OmnesAgent"; ValueData: """{app}\OmnesAgent.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\OmnesAgent.exe"; Description: "{cm:LaunchProgram,OmnesAgent}"; Flags: nowait postinstall skipifsilent

[Code]
function IsWebView2Installed: Boolean;
var
  Version: String;
begin
  Result :=
    RegQueryStringValue(HKLM64, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) or
    RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version);
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
  if not IsWebView2Installed then
  begin
    MsgBox('Microsoft Edge WebView2 Runtime не обнаружен. Для встроенного браузера установите WebView2 Runtime после установки OmnesAgent.', mbInformation, MB_OK);
  end;
end;
