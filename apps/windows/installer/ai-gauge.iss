#ifndef AppVersion
  #define AppVersion "0.3.0"
#endif
#ifndef BinaryPath
  #define BinaryPath "..\..\..\target\release\ai-gauge.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
AppId={{8E9B7D4C-2F5A-4B6E-9A1D-3C8F6E2B4A10}
AppName=AI Gauge
AppVersion={#AppVersion}
AppVerName=AI Gauge {#AppVersion}
AppPublisher=AI Gauge Contributors
AppPublisherURL=https://github.com/ydfk/ai-gauge
AppSupportURL=https://github.com/ydfk/ai-gauge/issues
AppUpdatesURL=https://github.com/ydfk/ai-gauge/releases
DefaultDirName={autopf}\AI Gauge
DefaultGroupName=AI Gauge
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=AI.Gauge_{#AppVersion}_x64-setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\ai-gauge.exe
UninstallDisplayName=AI Gauge
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
CloseApplicationsFilter=*.exe
RestartApplications=no
AppMutex=Local\AIGaugeAppMutex

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式 (Create a desktop shortcut)"; GroupDescription: "附加任务 (Additional tasks):"
Name: "autostart"; Description: "开机自动启动 AI Gauge (Start AI Gauge on Windows logon)"; GroupDescription: "附加任务 (Additional tasks):"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; DestName: "ai-gauge.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\AI Gauge"; Filename: "{app}\ai-gauge.exe"
Name: "{autodesktop}\AI Gauge"; Filename: "{app}\ai-gauge.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "AIGauge"; ValueData: """{app}\ai-gauge.exe"" --autostart"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\ai-gauge.exe"; Description: "立即启动 AI Gauge (Launch AI Gauge)"; Flags: nowait postinstall skipifsilent
Filename: "{app}\ai-gauge.exe"; Flags: nowait skipifnotsilent

[Code]
// 静默自动更新由旧进程拉起安装程序后立即退出，轮询等待旧进程释放互斥体再覆盖文件
function InitializeSetup(): Boolean;
var
  Attempts: Integer;
begin
  if WizardSilent() then
  begin
    Attempts := 0;
    while CheckForMutexes('Local\AIGaugeAppMutex') and (Attempts < 60) do
    begin
      Sleep(250);
      Attempts := Attempts + 1;
    end;
    Sleep(300);
  end;
  Result := True;
end;

// 清理运行期间通过应用设置写入的开机自启项
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'AIGauge');
  end;
end;
