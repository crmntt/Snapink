; Build after cargo build --release --locked, using Inno Setup 7.
#define Binary SourcePath + "..\target\release\Snapink.exe"
#define Version GetStringFileInfo(Binary, "ProductVersion")
#if Version == ""
  #error Build the Windows release executable before packaging.
#endif
#ifdef SmokeTest
  ; The packaging test must never change a real shortcut or login setting.
  #define Product "Snapink Setup Test"
  #define Identity "Snapink.SetupTest"
  #define RunKey "Software\SnapinkSetupTest\Run"
  #define Prefs "Software\SnapinkSetupTest"
#else
  #define Product "Snapink"
  #define Identity "Snapink.Desktop"
  #define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"
  #define Prefs "Software\Snapink"
#endif

[Setup]
AppId={#Identity}
AppName={#Product}
AppVersion={#Version}
AppPublisher=crmntt
AppPublisherURL=https://github.com/crmntt/Snapink
AppSupportURL=https://github.com/crmntt/Snapink/issues
AppUpdatesURL=https://github.com/crmntt/Snapink/releases/latest
VersionInfoVersion={#Version}
VersionInfoDescription={#Product} for Windows
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#Product}
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousTasks=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupArchitecture=x64
WizardStyle=modern dynamic
SetupIconFile=..\assets\Snapink.ico
UninstallDisplayIcon={app}\Snapink.exe
CloseApplications=no
RestartApplications=no
Compression=lzma2
SolidCompression=yes
OutputDir=..\target\release
#ifdef SmokeTest
OutputBaseFilename=Snapink-Setup-Test
#else
OutputBaseFilename=Snapink-Setup
#endif

[Messages]
WizardSelectTasks=Startup preference
SelectTasksDesc=Choose when to start Snapink.
SelectTasksLabel2=Setup will add Snapink to your Start menu. You can change this preference later in Settings.

[Tasks]
; Read the live app preference on reinstall, even if it changed since setup.
Name: "startup"; Description: "Start Snapink in the system tray when I sign in to Windows"; Check: StartupEnabled
Name: "startup"; Description: "Start Snapink in the system tray when I sign in to Windows"; Flags: unchecked; Check: not StartupEnabled

[Files]
Source: "{#Binary}"; DestDir: "{app}"; Flags: replacesameversion

[Icons]
Name: "{userprograms}\{#Product}"; Filename: "{app}\Snapink.exe"; Parameters: "--show"; IconFilename: "{app}\Snapink.exe"; AppUserModelID: "{#Identity}"; Comment: "Capture, annotate and record your screen"; Flags: uninsneveruninstall

[Registry]
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "{#Product}"; ValueData: """{app}\Snapink.exe"" --tray"; Tasks: startup
Root: HKCU; Subkey: "{#RunKey}"; ValueType: none; ValueName: "{#Product}"; Flags: deletevalue; Tasks: not startup; Check: StartupEnabled
Root: HKCU; Subkey: "{#Prefs}"; ValueType: string; ValueName: "StartMenuTarget"; ValueData: "{app}\Snapink.exe"

[Run]
Filename: "{app}\Snapink.exe"; Parameters: "--show"; Description: "Open Snapink"; Flags: nowait postinstall skipifsilent

[Code]
function StartupEnabled: Boolean;
var
  Command, Previous: String;
begin
  Result := False;
  if not RegQueryStringValue(HKCU, '{#RunKey}', '{#Product}', Command) then Exit;
  Result := CompareText(Command, ExpandConstant('"{app}\Snapink.exe" --tray')) = 0;
  if not Result and RegQueryStringValue(HKCU, '{#Prefs}', 'StartMenuTarget', Previous) then
    Result := CompareText(Command, '"' + Previous + '" --tray') = 0;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if FindWindowByClassName('{#Product}') <> 0 then
    Result := 'Choose Quit Snapink in the system tray, then click Install again.';
end;

function InitializeUninstall: Boolean;
begin
  Result := FindWindowByClassName('{#Product}') = 0;
  if not Result then
    SuppressibleMsgBox('Quit Snapink in the system tray before uninstalling.', mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Value, Target: String;
begin
  if Step <> usUninstall then Exit;
  Target := ExpandConstant('{app}\Snapink.exe');
  { Do not remove a portable copy's shortcut or sign-in command. }
  if RegQueryStringValue(HKCU, '{#RunKey}', '{#Product}', Value) and
     (CompareText(Value, '"' + Target + '" --tray') = 0) then
    RegDeleteValue(HKCU, '{#RunKey}', '{#Product}');
  if RegQueryStringValue(HKCU, '{#Prefs}', 'StartMenuTarget', Value) and
     (CompareText(Value, Target) = 0) then begin
    DeleteFile(ExpandConstant('{userprograms}\{#Product}.lnk'));
    RegDeleteValue(HKCU, '{#Prefs}', 'StartMenuTarget');
  end;
end;
