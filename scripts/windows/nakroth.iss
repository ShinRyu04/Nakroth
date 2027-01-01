; Nakroth IDE — Windows x64 Production Installer (Inno Setup 6)
; Builds: dist\Nakroth-Setup-1.1.17-x64.exe

#define MyAppName "Nakroth"
#ifndef MyAppVersion
#define MyAppVersion "1.1.17"
#endif
#define MyAppPublisher "ShinRyu04"
#define MyAppURL "https://github.com/ShinRyu04/Nakroth"
#define MyAppExeName "nakroth.exe"

[Setup]
AppId={{8F3B9C12-4A7E-4D1A-9E65-7B2C1F0A4E91}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Nakroth-Setup-{#MyAppVersion}-x64
SetupIconFile=..\..\assets\icon\nakroth.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
ChangesEnvironment=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "addtopath"; Description: "Add Nakroth CLI (nakroth, nk) to PATH"; GroupDescription: "System Integration:"
Name: "explorerdir"; Description: "Add 'Open with Nakroth' to Windows Explorer folder menu"; GroupDescription: "System Integration:"
Name: "explorerfile"; Description: "Add 'Open with Nakroth' to Windows Explorer file menu"; GroupDescription: "System Integration:"
Name: "openwithcode"; Description: "Register Nakroth in Windows 'Open With' menu for code files (.rs, .ts, .py, .json, .md, etc.)"; GroupDescription: "System Integration:"
Name: "defaultcodeassoc"; Description: "Set Nakroth as default icon & handler for code files (optional)"; GroupDescription: "System Integration:"; Flags: unchecked

[Files]
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\Nakroth-Windows-x64\nakroth.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\Nakroth-Windows-x64\bin\*"; DestDir: "{app}\bin"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; v1.1.16 Lite: purge the removed extension-host tree left behind by a v1.1.15 install.
Type: filesandordirs; Name: "{app}\third-party"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\third-party"

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Explorer context menu: Right-click inside folder background
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\Nakroth"; ValueType: string; ValueName: ""; ValueData: "Open with Nakroth"; Flags: uninsdeletekey; Tasks: explorerdir
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\Nakroth"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#MyAppExeName},0"; Tasks: explorerdir
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\Nakroth\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%V"""; Tasks: explorerdir

; Explorer context menu: Right-click on a folder
Root: HKA; Subkey: "Software\Classes\Directory\shell\Nakroth"; ValueType: string; ValueName: ""; ValueData: "Open with Nakroth"; Flags: uninsdeletekey; Tasks: explorerdir
Root: HKA; Subkey: "Software\Classes\Directory\shell\Nakroth"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#MyAppExeName},0"; Tasks: explorerdir
Root: HKA; Subkey: "Software\Classes\Directory\shell\Nakroth\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: explorerdir

; Explorer context menu: Right-click on a file
Root: HKA; Subkey: "Software\Classes\*\shell\Nakroth"; ValueType: string; ValueName: ""; ValueData: "Open with Nakroth"; Flags: uninsdeletekey; Tasks: explorerfile
Root: HKA; Subkey: "Software\Classes\*\shell\Nakroth"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#MyAppExeName},0"; Tasks: explorerfile
Root: HKA; Subkey: "Software\Classes\*\shell\Nakroth\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: explorerfile

; ProgID + Safe Open With registration for core code files
Root: HKA; Subkey: "Software\Classes\Nakroth.CodeFile"; ValueType: string; ValueName: ""; ValueData: "Nakroth Code Document"; Flags: uninsdeletekey; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\Nakroth.CodeFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\Nakroth.CodeFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.rs\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.tsx\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.js\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.py\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.json\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.toml\OpenWithProgids"; ValueType: none; ValueName: "Nakroth.CodeFile"; Flags: uninsdeletevalue; Tasks: openwithcode or defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.rs"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.ts"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.tsx"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.js"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.py"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.json"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.md"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc
Root: HKA; Subkey: "Software\Classes\.toml"; ValueType: string; ValueName: ""; ValueData: "Nakroth.CodeFile"; Tasks: defaultcodeassoc

; Add {app}\bin to User or System PATH safely (HKCU\Environment vs HKLM\...\Session Manager\Environment)
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}\bin"; Check: (not IsAdminInstallMode) and NeedsAddPath(ExpandConstant('{app}\bin')); Tasks: addtopath
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}\bin"; Check: IsAdminInstallMode and NeedsAddPath(ExpandConstant('{app}\bin')); Tasks: addtopath

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
function EnvRootKey: Integer;
begin
  if IsAdminInstallMode then
    Result := HKLM
  else
    Result := HKCU;
end;

function EnvSubKeyName: string;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

function NeedsAddPath(Param: string): boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(EnvRootKey, EnvSubKeyName, 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + UpperCase(Param) + ';', ';' + UpperCase(OrigPath) + ';') = 0;
end;

procedure RemovePathEntry(TargetDir: string);
var
  OrigPath, UpperTarget, NewPath, Part: string;
  SepPos: Integer;
begin
  if not RegQueryStringValue(EnvRootKey, EnvSubKeyName, 'Path', OrigPath) then
    exit;
  UpperTarget := UpperCase(TargetDir);
  NewPath := '';
  while Length(OrigPath) > 0 do
  begin
    SepPos := Pos(';', OrigPath);
    if SepPos > 0 then
    begin
      Part := Copy(OrigPath, 1, SepPos - 1);
      Delete(OrigPath, 1, SepPos);
    end
    else
    begin
      Part := OrigPath;
      OrigPath := '';
    end;
    if (Length(Part) > 0) and (UpperCase(Part) <> UpperTarget) then
    begin
      if Length(NewPath) > 0 then
        NewPath := NewPath + ';' + Part
      else
        NewPath := Part;
    end;
  end;
  RegWriteExpandStringValue(EnvRootKey, EnvSubKeyName, 'Path', NewPath);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemovePathEntry(ExpandConstant('{app}\bin'));
end;
