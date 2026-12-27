; The Windows installer, made with Inno Setup by build.sh: for the current
; user only, without administrator rights.
;
; Quiet: SlotPilot-…-setup.exe /VERYSILENT /SUPPRESSMSGBOXES
;        [/TASKS=autostart] [/DIR=…] [/LOG=…]
; The uninstaller (unins000.exe) takes /VERYSILENT too and then keeps the
; data.

#define Name "SlotPilot"
#define Url "https://github.com/element54/slotpilot"

[Setup]
; Never change it: it ties new versions and the uninstaller to what is
; installed.
AppId={{D57FC933-4B59-4CC0-A240-9BAC9BB0553E}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=element54
AppPublisherURL={#Url}
AppSupportURL={#Url}/issues
AppUpdatesURL={#Url}/releases
VersionInfoVersion={#Number}
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; The setup program itself stays a 32-bit one, as Inno Setup 6 made it: it
; runs on every Windows that SlotPilot runs on. It installs in 64-bit mode.
SetupArchitecture=x86
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\slotpilot-tray.exe
UninstallDisplayName={#Name}
OutputBaseFilename={#Name}-{#Version}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Takes the language of Windows, and asks only if it is neither of the two.
ShowLanguageDialog=auto
; The tray is asked to end (PrepareToInstall), which it may decline during a
; race; nothing is ever closed by force.
CloseApplications=no
RestartApplications=no
; The box shows how things are, not what was ticked the last time.
UsePreviousTasks=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
en.Autostart=Start SlotPilot when I log in
de.Autostart=SlotPilot beim Anmelden starten
en.StillRunning=SlotPilot is still running. End a race under way, quit SlotPilot in the tray (or close slotpilot-server) and try again.
de.StillRunning=SlotPilot läuft noch. Beenden Sie ein laufendes Rennen und SlotPilot im Infobereich (oder slotpilot-server) und versuchen Sie es noch einmal.
en.DeleteData=Delete SlotPilot's data too? Drivers, cars, tracks, results and settings would be gone for good.%n%n%1
de.DeleteData=Auch die Daten von SlotPilot löschen? Fahrer, Autos, Bahnen, Ergebnisse und Einstellungen wären endgültig weg.%n%n%1
en.DataNotDeleted=Not everything could be deleted in%n%1
de.DataNotDeleted=Nicht alles ließ sich löschen in%n%1

[Tasks]
; Once it is on, only the switch in the tray's menu changes it.
Name: "autostart"; Description: "{cm:Autostart}"; Flags: unchecked; Check: not AutostartIsOn

[Files]
Source: "{#Stage}\slotpilot-tray.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\slotpilot-server.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Stage}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\third-party\*"; DestDir: "{app}\third-party"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\slotpilot-tray.exe"

[Run]
Filename: "{app}\slotpilot-tray.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[Code]
// Autostart as the tray's own switch does it, see
// crates/slotpilot-tray/src/autostart.rs: the value in the Run key, and one
// in StartupApproved with which Windows switches it off (first byte odd).
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  ApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';
  AutostartValue = 'SlotPilot';

function Tray: String;
begin
  Result := ExpandConstant('{app}\slotpilot-tray.exe');
end;

// Whether the SlotPilot in the folder chosen starts at login.
function AutostartIsOn: Boolean;
var
  Command: String;
  Approved: AnsiString;
begin
  Result := RegQueryStringValue(HKCU, RunKey, AutostartValue, Command) and
    (Pos(Lowercase('"' + AddBackslash(WizardDirValue) + 'slotpilot-tray.exe"'),
       Lowercase(Command)) = 1);
  if Result and RegQueryBinaryValue(HKCU, ApprovedKey, AutostartValue, Approved) then
    if Length(Approved) > 0 then
      Result := Ord(Approved[1]) mod 2 = 0;
end;

procedure SwitchAutostartOn;
begin
  if not RegWriteStringValue(HKCU, RunKey, AutostartValue, '"' + Tray + '" --autostart') then
    Log('Cannot write the autostart entry');
  RegDeleteValue(HKCU, ApprovedKey, AutostartValue);
end;

// Leaves the entry of a SlotPilot somewhere else alone.
procedure RemoveAutostart;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, AutostartValue, Command) then
    if Pos(Lowercase('"' + Tray + '"'), Lowercase(Command)) = 1 then
    begin
      RegDeleteValue(HKCU, RunKey, AutostartValue);
      RegDeleteValue(HKCU, ApprovedKey, AutostartValue);
    end;
end;

// Whether a program can be replaced, i.e. is not running.
function IsFree(const Name: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := not FileExists(Name);
  if not Result then
    try
      Stream := TFileStream.Create(Name, fmOpenReadWrite or fmShareExclusive);
      Stream.Free;
      Result := True;
    except
      Log(Name + ': ' + GetExceptionMessage);
    end;
end;

// Asks the tray to end, which ends the service in order; during a race the
// tray asks the user first. False if either still runs, also a service that
// was started without the tray.
function EndSlotPilot: Boolean;
var
  Code, Tries: Integer;
begin
  Result := True;
  if FileExists(Tray) and
     Exec(Tray, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) then
  begin
    Log(Format('slotpilot-tray --quit: %d', [Code]));
    Result := Code = 0;
  end;
  if not Result then
    Exit;
  // Windows may hold the files a moment longer.
  for Tries := 1 to 20 do
  begin
    Result := IsFree(Tray) and IsFree(ExpandConstant('{app}\slotpilot-server.exe'));
    if Result then
      Exit;
    Sleep(250);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if EndSlotPilot then
    Result := ''
  else
    Result := CustomMessage('StillRunning');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('autostart') then
    SwitchAutostartOn;
end;

function InitializeUninstall: Boolean;
begin
  Result := EndSlotPilot;
  while not Result do
  begin
    if SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
      Exit;
    Result := EndSlotPilot;
  end;
end;

// The folder the service uses unless SLOTPILOT_DATA_DIR names another, which
// is never touched here.
function DataFolder: String;
begin
  Result := ExpandConstant('{userappdata}\SlotPilot');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveAutostart;
  if (CurUninstallStep = usPostUninstall) and DirExists(DataFolder) and not UninstallSilent then
    if SuppressibleMsgBox(FmtMessage(CustomMessage('DeleteData'), [DataFolder]),
         mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      if not DelTree(DataFolder, True, True, True) then
        MsgBox(FmtMessage(CustomMessage('DataNotDeleted'), [DataFolder]), mbError, MB_OK);
end;
