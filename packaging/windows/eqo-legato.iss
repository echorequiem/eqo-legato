; Eqo Legato · Windows kurulum programı (Inno Setup 6).
;
; Derleme: packaging\windows\paketle.ps1 bunu kendisi çağırır. Elle derlemek için:
;   iscc /DAppVersion=1.0.0 /DSourceDir=<hazırlık klasörü> /DOutputDir=<çıktı> eqo-legato.iss
;
; SourceDir içinde beklenenler: eqo-legato.exe, eqo-legato-cli.exe, ffmpeg\ (ffmpeg.exe ve
; lisansı), LICENSE.txt, README.md.

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\hazirlik"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{6F2C8E4B-3A1D-4F7E-9C2B-E9CCFB9A15EE}
AppName=Eqo Legato
AppVersion={#AppVersion}
AppVerName=Eqo Legato {#AppVersion}
AppPublisher=Echo Masterworks
DefaultDirName={autopf}\Eqo Legato
DefaultGroupName=Eqo Legato
DisableProgramGroupPage=yes
LicenseFile={#SourceDir}\LICENSE.txt
OutputDir={#OutputDir}
OutputBaseFilename=Eqo-Legato-{#AppVersion}-Setup
SetupIconFile=..\..\assets\icon\eqo-legato.ico
UninstallDisplayIcon={app}\eqo-legato.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Kullanıcı yönetici izni olmadan da kendi hesabına kurabilir.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "portuguese"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "dutch"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "polish"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "czech"; MessagesFile: "compiler:Languages\Czech.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "danish"; MessagesFile: "compiler:Languages\Danish.isl"
Name: "finnish"; MessagesFile: "compiler:Languages\Finnish.isl"
Name: "norwegian"; MessagesFile: "compiler:Languages\Norwegian.isl"
Name: "slovak"; MessagesFile: "compiler:Languages\Slovak.isl"
Name: "slovenian"; MessagesFile: "compiler:Languages\Slovenian.isl"
Name: "bulgarian"; MessagesFile: "compiler:Languages\Bulgarian.isl"
Name: "hungarian"; MessagesFile: "compiler:Languages\Hungarian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "assoc"; Description: ".legato"; GroupDescription: "{cm:AssocFileExtension,Eqo Legato,.legato}"

[Files]
Source: "{#SourceDir}\eqo-legato.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\eqo-legato-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ffmpeg\*"; DestDir: "{app}\ffmpeg"; Flags: ignoreversion recursesubdirs
Source: "{#SourceDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Eqo Legato"; Filename: "{app}\eqo-legato.exe"
Name: "{autodesktop}\Eqo Legato"; Filename: "{app}\eqo-legato.exe"; Tasks: desktopicon

[Registry]
; .legato proje dosyaları çift tıklanınca Eqo Legato ile açılır.
Root: HKA; Subkey: "Software\Classes\.legato"; ValueType: string; ValueName: ""; ValueData: "EqoLegato.Project"; Flags: uninsdeletevalue; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\EqoLegato.Project"; ValueType: string; ValueName: ""; ValueData: "Eqo Legato"; Flags: uninsdeletekey; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\EqoLegato.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\eqo-legato.exe,0"; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\EqoLegato.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\eqo-legato.exe"" ""%1"""; Tasks: assoc

[Run]
Filename: "{app}\eqo-legato.exe"; Description: "{cm:LaunchProgram,Eqo Legato}"; Flags: nowait postinstall skipifsilent
