; Pemasang Windows. Dipasang untuk satu pengguna saja, jadi tidak butuh izin admin.
#ifndef Versi
  #error Jalankan lewat scripts/rakit-windows.sh
#endif

[Setup]
AppId={{6F0D6C1E-6E1B-4C0B-9C54-0C7D2B1F7A20}
AppName=Legaku
AppVersion={#Versi}
AppPublisher=Arunevi
AppPublisherURL=https://github.com/Arunevi/legaku
VersionInfoVersion={#Versi}
DefaultDirName={localappdata}\Programs\Legaku
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\crates\legaku-app\assets\legaku.ico
UninstallDisplayIcon={app}\legaku.exe
UninstallDisplayName=Legaku
OutputDir=..\dist
OutputBaseFilename=Legaku-{#Versi}-Windows
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Files]
Source: "..\target\release\legaku.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\legaku-app\assets\icons\LICENSE"; DestDir: "{app}"; DestName: "Lisensi ikon Lucide.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Legaku"; Filename: "{app}\legaku.exe"
Name: "{autodesktop}\Legaku"; Filename: "{app}\legaku.exe"; Tasks: desktop

[Tasks]
Name: desktop; Description: "Buat pintasan di Desktop"

[Run]
Filename: "{app}\legaku.exe"; Description: "Buka Legaku"; Flags: nowait postinstall skipifsilent
