; Windows installer of StokesForge (#332), built by scripts/app-dist-windows.sh
; with Inno Setup 6 (ISCC.exe):
;   ISCC /DAppVersion=1.0.0 /DSourceDir=<assembled folder> /DOutputDir=<output> stokesforge.iss
; SourceDir is the staging folder already tested by scripts/app-dist-windows.sh;
; the installer adds nothing to what it contains. No code signing for now:
; Windows shows "unknown publisher" (SmartScreen) at launch.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #error SourceDir must point to the folder assembled by scripts/app-dist-windows.sh
#endif
#ifndef Suffix
  #define Suffix ""
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif
; Class of the graph embedded in Word and PowerPoint (#579), written as Inno
; wants it (`{{` is a literal brace). Frozen; see [Registry].
#define OleClsid "{{5A3F9C10-7B2E-4D18-9E6A-0C5F2B7D1E44}"
; The COM server must be in the staging folder, or the object would be
; registered for a program that is not installed.
#if !FileExists(SourceDir + "\stokesforge-ole.exe")
  #error stokesforge-ole.exe is missing from SourceDir (scripts/app-dist-windows.sh builds it)
#endif
; Official build only (#388): /DLogoDir=<folder holding stokesforge.ico and
; stokesforge-project.ico>. Without it the installer has no icon of its own and
; the .stf files keep the system's, as before. SourceDir then also carries
; stokesforge-project.ico (scripts/logo-dist.sh install ... windows).

[Setup]
; Stable identity of the application: never change it, it links updates and
; uninstallation.
AppId={{B7D2C4F0-5C1E-4B7A-9E36-2A8F1D4C6E91}
AppName=StokesForge
AppVersion={#AppVersion}
AppPublisher=StokesForge
DefaultDirName={autopf}\StokesForge
DefaultGroupName=StokesForge
DisableProgramGroupPage=yes
OutputDir={#OutputDir}
OutputBaseFilename=StokesForge-{#AppVersion}{#Suffix}-windows-setup
LicenseFile={#SourceDir}\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Per user by default (no administrator rights); the wizard offers installation
; for all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UninstallDisplayIcon={app}\stokesforge-app.exe
#ifdef LogoDir
SetupIconFile={#LogoDir}\stokesforge.ico
#endif
ChangesAssociations=yes

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{group}\StokesForge"; Filename: "{app}\stokesforge-app.exe"
Name: "{group}\Uninstall StokesForge"; Filename: "{uninstallexe}"

[Registry]
; Association of .stf projects: "Open with" StokesForge, without overwriting the
; default program already chosen by the user (OpenWithProgids).
Root: HKA; Subkey: "Software\Classes\.stf\OpenWithProgids"; ValueType: string; ValueName: "StokesForge.Project"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\StokesForge.Project"; ValueType: string; ValueName: ""; ValueData: "StokesForge project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\StokesForge.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\stokesforge-app.exe"" ""%1"""
#ifdef LogoDir
Root: HKA; Subkey: "Software\Classes\StokesForge.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\stokesforge-project.ico"
#endif

; Graph embedded in Word and PowerPoint (#579): the COM local server
; stokesforge-ole.exe is the program of the object. The class, its ProgIDs and
; its icon are frozen (invariant 12, `ole_object` of stokesforge-persistence);
; tests/installer.rs of stokesforge-ole compares them with this file. The class
; is written in BOTH registry views (HKA64 and HKA32): a 32-bit Office looks
; for it in the 32-bit one. No `Insertable` key: the object is created by
; pasting a graph (clipboard, #579 lot L4), not from the Insert Object list.
; The ProgIDs live in the shared part of Classes: written once.
Root: HKA; Subkey: "Software\Classes\StokesForge.Graph.1"; ValueType: string; ValueName: ""; ValueData: "StokesForge Graph"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\StokesForge.Graph.1\CLSID"; ValueType: string; ValueName: ""; ValueData: "{#OleClsid}"
Root: HKA; Subkey: "Software\Classes\StokesForge.Graph"; ValueType: string; ValueName: ""; ValueData: "StokesForge Graph"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\StokesForge.Graph\CLSID"; ValueType: string; ValueName: ""; ValueData: "{#OleClsid}"
Root: HKA; Subkey: "Software\Classes\StokesForge.Graph\CurVer"; ValueType: string; ValueName: ""; ValueData: "StokesForge.Graph.1"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}"; ValueType: string; ValueName: ""; ValueData: "StokesForge Graph"; Flags: uninsdeletekey
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\LocalServer32"; ValueType: string; ValueName: ""; ValueData: """{app}\stokesforge-ole.exe"""
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\InprocHandler32"; ValueType: string; ValueName: ""; ValueData: "ole32.dll"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\ProgID"; ValueType: string; ValueName: ""; ValueData: "StokesForge.Graph.1"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\VersionIndependentProgID"; ValueType: string; ValueName: ""; ValueData: "StokesForge.Graph"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\verb\0"; ValueType: string; ValueName: ""; ValueData: "&Edit,0,2"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\MiscStatus"; ValueType: string; ValueName: ""; ValueData: "0"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\MiscStatus\1"; ValueType: string; ValueName: ""; ValueData: "528"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\DataFormats\GetSet\0"; ValueType: string; ValueName: ""; ValueData: "14,1,64,1"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\AuxUserType\2"; ValueType: string; ValueName: ""; ValueData: "StokesForge Graph"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\AuxUserType\3"; ValueType: string; ValueName: ""; ValueData: "StokesForge"
Root: HKA64; Subkey: "Software\Classes\CLSID\{#OleClsid}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\stokesforge-app.exe,0"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}"; ValueType: string; ValueName: ""; ValueData: "StokesForge Graph"; Flags: uninsdeletekey
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\LocalServer32"; ValueType: string; ValueName: ""; ValueData: """{app}\stokesforge-ole.exe"""
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\InprocHandler32"; ValueType: string; ValueName: ""; ValueData: "ole32.dll"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\ProgID"; ValueType: string; ValueName: ""; ValueData: "StokesForge.Graph.1"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\VersionIndependentProgID"; ValueType: string; ValueName: ""; ValueData: "StokesForge.Graph"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\verb\0"; ValueType: string; ValueName: ""; ValueData: "&Edit,0,2"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\MiscStatus"; ValueType: string; ValueName: ""; ValueData: "0"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\MiscStatus\1"; ValueType: string; ValueName: ""; ValueData: "528"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\DataFormats\GetSet\0"; ValueType: string; ValueName: ""; ValueData: "14,1,64,1"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\AuxUserType\2"; ValueType: string; ValueName: ""; ValueData: "StokesForge Graph"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\AuxUserType\3"; ValueType: string; ValueName: ""; ValueData: "StokesForge"
Root: HKA32; Subkey: "Software\Classes\CLSID\{#OleClsid}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\stokesforge-app.exe,0"

[UninstallDelete]
; CPython writes __pycache__ at run time: they are not installed files, without
; this the folder would survive uninstallation.
Type: filesandordirs; Name: "{app}\lib"

[Run]
Filename: "{app}\stokesforge-app.exe"; Description: "Launch StokesForge"; Flags: nowait postinstall skipifsilent

[Code]
{ Word, PowerPoint and Excel keep the class registered in memory: measured
  (#579), a PowerPoint left open still started the program after it was
  removed. The uninstaller asks to close them first. }
function OfficeIsOpen(): Boolean;
begin
  Result := (FindWindowByClassName('OpusApp') <> 0)
    or (FindWindowByClassName('PPTFrameClass') <> 0)
    or (FindWindowByClassName('XLMAIN') <> 0);
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  { A silent uninstall never asks (scripts/app-dist-windows.sh, updates). }
  if UninstallSilent then
    Exit;
  while OfficeIsOpen() do
  begin
    if MsgBox('Word, PowerPoint or Excel is open and may still hold StokesForge graphs. '
      + 'Close it, then choose Retry to continue the uninstallation, or Cancel to keep StokesForge.',
      mbConfirmation, MB_RETRYCANCEL) <> IDRETRY then
    begin
      Result := False;
      Exit;
    end;
  end;
end;
