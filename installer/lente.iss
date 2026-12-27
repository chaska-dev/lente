; Installer of Lente, made with Inno Setup 6.
;   iscc /DVersion=1.2.3 /DProgram=..\target\release\lente.exe installer\lente.iss
; It installs for the current user, without asking for administrator rights.

#ifndef Version
  #error Pass the version: /DVersion=1.2.3
#endif
#ifndef Program
  #define Program "..\target\release\lente.exe"
#endif

[Setup]
; The program looks for this id after updating itself: see src/update.rs.
AppId={{1E8CB1C6-9A0B-4B52-9F2E-5B0B7F6C3D41}
AppName=Lente
AppVersion={#Version}
AppVerName=Lente {#Version}
UninstallDisplayName=Lente
UninstallDisplayIcon={app}\lente.exe
AppPublisher=chaska-dev
AppPublisherURL=https://github.com/chaska-dev/lente
AppSupportURL=https://github.com/chaska-dev/lente/issues
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Lente
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=..\LICENSE
SetupIconFile=..\assets\lente.ico
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\installer
OutputBaseFilename=Lente-Setup

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
es.WebViewTitle=Preparando WebView2
en.WebViewTitle=Preparing WebView2
pt.WebViewTitle=Preparando o WebView2
es.WebViewText=Lente muestra las páginas con este componente de Microsoft, y no está en este equipo.
en.WebViewText=Lente shows pages with this Microsoft component, which is not on this computer.
pt.WebViewText=O Lente mostra as páginas com este componente da Microsoft, que não está neste computador.
es.NoAccess=No se puede escribir en esta carpeta sin permisos de administrador. Elige otra, para que Lente también pueda actualizarse sola.
en.NoAccess=This folder needs administrator rights to write to. Choose another one, so Lente can also update itself.
pt.NoAccess=Esta pasta exige permissões de administrador para gravar. Escolha outra, para que o Lente também possa se atualizar sozinho.
es.DeleteData=¿Borrar también tus cuentas, sesiones y fotos de Lente en este equipo?%n%nSi piensas volver a instalarla, elige No.
en.DeleteData=Also delete your Lente accounts, sessions and photos from this computer?%n%nChoose No if you plan to install it again.
pt.DeleteData=Apagar também suas contas, sessões e fotos do Lente neste computador?%n%nEscolha Não se pretende instalar de novo.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
; Inno Setup keeps the program that is there if it is newer than this one.
Source: "{#Program}"; DestDir: "{app}"; DestName: "lente.exe"

[Icons]
Name: "{autoprograms}\Lente"; Filename: "{app}\lente.exe"
Name: "{autodesktop}\Lente"; Filename: "{app}\lente.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\lente.exe"; Description: "{cm:LaunchProgram,Lente}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What an update of the program can leave.
Type: files; Name: "{app}\lente.old"
Type: files; Name: "{app}\lente.new"

[Code]
const
  // Microsoft's small installer. It downloads the current version for this computer.
  WebViewUrl = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';
  WebViewKey = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function HasVersion(Root: Integer; Key: String): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(Root, Key, 'pv', Version)
    and (Version <> '') and (Version <> '0.0.0.0');
end;

// As Microsoft documents it: for the whole computer or only for this user.
function HasWebView(): Boolean;
begin
  Result := HasVersion(HKLM32, 'SOFTWARE\' + WebViewKey)
    or HasVersion(HKCU, 'Software\' + WebViewKey);
end;

// If anything fails, the installation goes on: Lente offers to install it when it opens.
procedure InstallWebView();
var
  Page: TOutputMarqueeProgressWizardPage;
  Code: Integer;
begin
  Page := CreateOutputMarqueeProgressPage(CustomMessage('WebViewTitle'), CustomMessage('WebViewText'));
  Page.Show;
  try
    try
      Page.Animate;
      DownloadTemporaryFile(WebViewUrl, 'webview2.exe', '', nil);
      Page.Animate;
      if Exec(ExpandConstant('{tmp}\webview2.exe'), '/silent /install', '', SW_HIDE,
        ewWaitUntilTerminated, Code) then
        Log(Format('WebView2 installer finished with code %d', [Code]))
      else
        Log('WebView2 installer did not start: ' + SysErrorMessage(Code));
    except
      Log('WebView2 could not be downloaded: ' + GetExceptionMessage);
    end;
  finally
    Page.Hide;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if HasWebView() and (ExpandConstant('{param:TESTWEBVIEW|0}') <> '1') then
    Log('WebView2 is already installed')
  else
    InstallWebView();
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Dir, Parent, Probe: String;
begin
  Result := True;
  if CurPageID <> wpSelectDir then
    Exit;
  Dir := RemoveBackslashUnlessRoot(WizardDirValue);
  // The closest folder that exists says whether the rest can be created.
  while not DirExists(Dir) do
  begin
    Parent := ExtractFileDir(Dir);
    if (Parent = Dir) or (Parent = '') then
      Exit;
    Dir := Parent;
  end;
  Probe := AddBackslash(Dir) + 'lente-setup.tmp';
  if SaveStringToFile(Probe, '', False) then
    DeleteFile(Probe)
  else
  begin
    Result := False;
    SuppressibleMsgBox(CustomMessage('NoAccess'), mbError, MB_OK, IDOK);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{localappdata}\Lente');
  if (CurUninstallStep = usPostUninstall) and DirExists(Data)
    and (SuppressibleMsgBox(CustomMessage('DeleteData'), mbConfirmation,
      MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    DelTree(Data, True, True, True);
end;
