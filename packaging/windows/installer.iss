#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\stage"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif
#ifndef OutputBaseName
  #define OutputBaseName "moka-v" + AppVersion + "-windows-x64-setup"
#endif

; 装到当前用户目录，静默升级不弹 UAC。
; 程序旁的 runtime\ 不在安装清单里，升级时会留下来。

[Setup]
AppId={{A7C3E1B2-5D48-4F0A-9C6E-2B8D4F1A7E30}
AppName=Moka
AppVersion={#AppVersion}
AppPublisher=Moka
AppPublisherURL=https://github.com/xuanjinya168/moka
AppSupportURL=https://github.com/xuanjinya168/moka/issues
DefaultDirName={localappdata}\Programs\Moka
DefaultGroupName=Moka
DisableProgramGroupPage=yes
UsePreviousAppDir=yes
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
PrivilegesRequired=lowest
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseName}
SetupIconFile=..\..\crates\moka-gui\assets\app.ico
UninstallDisplayIcon={app}\moka.exe

[Languages]
; Chocolatey 的 Inno Setup 6.7 不自带简体中文，语言文件放在脚本同目录。
Name: "chinesesimplified"; MessagesFile: "ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\moka.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Moka"; Filename: "{app}\moka.exe"
Name: "{group}\卸载 Moka"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Moka"; Filename: "{app}\moka.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\moka.exe"; Description: "{cm:LaunchProgram,Moka}"; Flags: nowait postinstall skipifsilent
; 应用内更新用 /SILENT 跑这个安装包，装完再打开新版本。
Filename: "{app}\moka.exe"; Flags: nowait; Check: WizardSilent
