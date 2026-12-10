; =============================================================================
; Inno Setup 6 Installer Script: PunteroDidactico v4.0.0
; =============================================================================
; Autor: Samuel Zapata Jurado
; Licencia: MIT (software libre, distribución gratuita)
; =============================================================================

#define MyAppName "PunteroDidactico"
#define MyAppVersion "4.0.0"
#define MyAppPublisher "Samuel Zapata Jurado"
#define MyAppURL "https://menteconciencia.com/apps/punterodidactico"
#define MyAppExeName "PunteroDidactico.exe"
#define MyAppId "{{5C8D3E19-4B2A-4F71-9E03-2D6B8A14F7C2}}"
#define MyAppMutex "Local\PunteroDidactico_una_copia"
#define MyAppUserModelId "SamuelZapataJurado.PunteroDidactico5"

#ifndef ExePath
  #define ExePath "C:\Herramientas\punterodidactico\empaquetado\PunteroDidactico.exe"
#endif
#ifndef OutDir
  #define OutDir "C:\Herramientas\punterodidactico\empaquetado"
#endif

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} v{#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL=https://github.com/samuelzapatajurado/punterodidactico
AppUpdatesURL=https://github.com/samuelzapatajurado/punterodidactico/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir={#OutDir}
OutputBaseFilename=PunteroDidactico_Setup_v{#MyAppVersion}
SetupIconFile=..\punterodidactico_v2.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UninstallDisplayIcon={app}\{#MyAppExeName}
MinVersion=10.0.18362
DisableProgramGroupPage=auto
CloseApplications=force
AppMutex={#MyAppMutex}

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
spanish.CreateDesktopIcon=Crear acceso directo en el &Escritorio
spanish.AppRunningInstall=PunteroDidactico está abierto en este momento.%n%nCiérralo (Ctrl+Alt+Q) antes de continuar con la instalación.
spanish.AppRunningUninstall=PunteroDidactico está abierto en este momento.%n%nCiérralo (Ctrl+Alt+Q) antes de continuar con la desinstalación.
spanish.RetainSettingsPrompt=¿Deseas conservar tus ajustes personalizados (atajos, colores y posición de la barra) en %1?%n%nSelecciona «Sí» para conservarlos o «No» para borrarlos también.

english.CreateDesktopIcon=Create a &desktop shortcut
english.AppRunningInstall=PunteroDidactico is currently running.%n%nPlease close it (Ctrl+Alt+Q) before continuing with setup.
english.AppRunningUninstall=PunteroDidactico is currently running.%n%nPlease close it (Ctrl+Alt+Q) before uninstalling.
english.RetainSettingsPrompt=Do you want to keep your custom settings (shortcuts, colors, and toolbar position) in %1?%n%nSelect "Yes" to keep them or "No" to delete them as well.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\AVISOS_DE_TERCEROS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CITATION.cff"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licencias\Rust_y_librerias.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion
Source: "..\licencias\SourceSans3_OFL.txt"; DestDir: "{app}\licencias"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; AppUserModelID: "{#MyAppUserModelId}"; Comment: "Puntero láser, marcador, resaltador y lupa para dar clase"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; AppUserModelID: "{#MyAppUserModelId}"; Comment: "Puntero láser, marcador, resaltador y lupa para dar clase"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
function CheckPunteroRunning(): Boolean;
begin
  Result := CheckForMutexes('{#MyAppMutex}');
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
  if CheckPunteroRunning() then
  begin
    MsgBox(ExpandConstant('{cm:AppRunningInstall}'), mbCriticalError, MB_OK);
    Result := False;
    Exit;
  end;
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  if CheckPunteroRunning() then
  begin
    MsgBox(ExpandConstant('{cm:AppRunningUninstall}'), mbCriticalError, MB_OK);
    Result := False;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  StartupLnk: String;
  OldStartupLnk: String;
  SettingsPath: String;
  PromptMsg: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    StartupLnk := ExpandConstant('{userstartup}\PunteroDidactico.lnk');
    if FileExists(StartupLnk) then DeleteFile(StartupLnk);
    OldStartupLnk := ExpandConstant('{userstartup}\Iniciar PunteroDidactico.lnk');
    if FileExists(OldStartupLnk) then DeleteFile(OldStartupLnk);

    SettingsPath := ExpandConstant('{userappdata}\PunteroDidactico');
    if DirExists(SettingsPath) then
    begin
      PromptMsg := FmtMessage(ExpandConstant('{cm:RetainSettingsPrompt}'), [SettingsPath]);
      if MsgBox(PromptMsg, mbConfirmation, MB_YESNO) = IDNO then
      begin
        DelTree(SettingsPath, True, True, True);
      end;
    end;
  end;
end;
