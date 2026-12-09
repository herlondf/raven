; Inno Setup script for the Windows installer (raven-windows-x86_64-setup.exe),
; the same layout as Spider's (github.com/herlondf/spider, packaging/windows/spider.iss).
; Built by the CI (.github/workflows/ci.yml, job "Instalador do Windows"):
;   iscc /DAppVersion=0.3.0 /DSourceDir=..\..\target\release /DOutputDir=..\..\dist packaging\windows\raven.iss
; SourceDir holds raven.exe (`tauri build --no-bundle`, cross-compiled by
; scripts/package.sh) and raven-cli.exe.
; Installs per user by default (no admin); the first page offers "for all users".
; The in-app updater (app/src-tauri/src/update.rs) runs it with
; /SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /RELAUNCH=1.
;
; WebView2: Raven is a Tauri app and needs the Microsoft Edge WebView2 Runtime
; (built into Windows 11 and current Windows 10). When it is missing, setup
; downloads Microsoft's Evergreen bootstrapper and runs it, as Tauri's own
; installer does by default ("downloadBootstrapper").
;
; Raven up to 0.2.x shipped Tauri's NSIS installer; setup removes that copy
; (its uninstaller, silently, keeping the user's data) so only one Raven stays.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\target\release"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
; Never change the AppId: Windows (and winget) use it to find the installed copy.
AppId={{7AF7AD00-768A-4354-8C98-26522BF8A7DC}
AppName=Raven
AppVersion={#AppVersion}
AppVerName=Raven {#AppVersion}
AppPublisher=Herlon D. Filgueira
AppPublisherURL=https://github.com/herlondf/raven
AppSupportURL=https://github.com/herlondf/raven/issues
AppUpdatesURL=https://github.com/herlondf/raven/releases
DefaultDirName={autopf}\Raven
DefaultGroupName=Raven
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=raven-windows-x86_64-setup
SetupIconFile=..\..\app\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\raven.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ChangesEnvironment=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
english.AddToPath=Add raven-cli to the PATH
english.CommandLine=Command line:
english.InstallingWebView2=Installing the Microsoft Edge WebView2 Runtime...
english.WebView2Failed=Could not install the Microsoft Edge WebView2 Runtime, which Raven needs. Install it from https://go.microsoft.com/fwlink/p/?LinkId=2124703 and open Raven again.
brazilianportuguese.AddToPath=Adicionar a raven-cli ao PATH
brazilianportuguese.CommandLine=Linha de comando:
brazilianportuguese.InstallingWebView2=Instalando o Microsoft Edge WebView2 Runtime...
brazilianportuguese.WebView2Failed=Não foi possível instalar o Microsoft Edge WebView2 Runtime, de que o Raven precisa. Instale-o por https://go.microsoft.com/fwlink/p/?LinkId=2124703 e abra o Raven de novo.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addtopath"; Description: "{cm:AddToPath}"; GroupDescription: "{cm:CommandLine}"

[Files]
Source: "{#SourceDir}\raven.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\raven-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\app\src-tauri\icons\icon.ico"; DestDir: "{app}"; DestName: "raven.ico"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Raven"; Filename: "{app}\raven.exe"; IconFilename: "{app}\raven.ico"
Name: "{autodesktop}\Raven"; Filename: "{app}\raven.exe"; IconFilename: "{app}\raven.ico"; Tasks: desktopicon

[Registry]
; The user's PATH (or the machine's, when installed for all users).
Root: HKA; Subkey: "{code:EnvKey}"; ValueType: expandsz; ValueName: "Path"; \
  ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsAddPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\raven.exe"; Description: "{cm:LaunchProgram,Raven}"; Flags: nowait postinstall skipifsilent
; After an in-app update (silent), start the new version.
Filename: "{app}\raven.exe"; Flags: nowait; Check: Relaunch

[Code]
const
  WebView2Client = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WebView2Bootstrapper = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';

function EnvKey(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

function NeedsAddPath(Dir: String): Boolean;
var
  Path: String;
  Root: Integer;
begin
  if IsAdminInstallMode then Root := HKEY_LOCAL_MACHINE else Root := HKEY_CURRENT_USER;
  if not RegQueryStringValue(Root, EnvKey(''), 'Path', Path) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Path) + ';') = 0;
end;

function Relaunch: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;

{ The WebView2 Runtime registers its version ("pv") per machine (32-bit view)
  or per user; the same keys Tauri's installer checks. }
function HasWebView2Version(Root: Integer; Key: String): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(Root, Key, 'pv', Version)
    and (Version <> '') and (Version <> '0.0.0.0');
end;

function WebView2Installed: Boolean;
begin
  Result := HasWebView2Version(HKLM32, 'SOFTWARE\' + WebView2Client)
    or HasWebView2Version(HKLM64, 'SOFTWARE\' + WebView2Client)
    or HasWebView2Version(HKCU, 'Software\' + WebView2Client);
end;

procedure InstallWebView2;
var
  Bootstrapper: String;
  ResultCode: Integer;
begin
  if WebView2Installed then exit;
  WizardForm.StatusLabel.Caption := CustomMessage('InstallingWebView2');
  try
    DownloadTemporaryFile(WebView2Bootstrapper, 'MicrosoftEdgeWebview2Setup.exe', '', nil);
    Bootstrapper := ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe');
    if not Exec(Bootstrapper, '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ResultCode)
      or (ResultCode <> 0) then
      SuppressibleMsgBox(CustomMessage('WebView2Failed'), mbError, MB_OK, IDOK);
  except
    SuppressibleMsgBox(CustomMessage('WebView2Failed'), mbError, MB_OK, IDOK);
  end;
end;

{ Raven up to 0.2.x came with Tauri's NSIS installer, registered under
  Uninstall\Raven (per user, or per machine). Runs its uninstaller silently in
  place (_?=) so it finishes before the new files go in; it keeps the user's
  data unless asked otherwise, and in silent mode nobody asks. }
procedure RemoveTauriCopy(Root: Integer);
var
  Uninstaller, Dir: String;
  ResultCode: Integer;
begin
  if not RegQueryStringValue(Root, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Raven',
    'UninstallString', Uninstaller) then exit;
  Uninstaller := RemoveQuotes(Uninstaller);
  if not FileExists(Uninstaller) then exit;
  Dir := ExtractFileDir(Uninstaller);
  if Exec(Uninstaller, '/S _?=' + Dir, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    DeleteFile(Uninstaller);
    RemoveDir(Dir);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
  begin
    RemoveTauriCopy(HKEY_CURRENT_USER);
    if IsAdminInstallMode then RemoveTauriCopy(HKEY_LOCAL_MACHINE);
  end
  else if CurStep = ssPostInstall then
    InstallWebView2;
end;
