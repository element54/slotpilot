# Installs, runs, upgrades and uninstalls with the Windows installer, and
# runs the programs from the archive. Only for a throwaway machine: it uses
# the user's own folders and registry.
#
#   packaging/test/windows.ps1 -Packages dist/packages
#
# What needs eyes is not tested: SmartScreen, the icon in the tray, the
# installer's pages and the question whether to delete the data.
param([Parameter(Mandatory)] [string] $Packages)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not $env:CI) { throw 'only for a throwaway machine (set CI=1 if this is one)' }

$setup = (Get-Item "$Packages/SlotPilot-*-windows-x86_64-setup.exe").FullName
$zip = (Get-Item "$Packages/slotpilot-v*-x86_64-pc-windows-msvc.zip").FullName
$work = (New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) "slotpilot-$PID")).FullName
$app = "$env:LOCALAPPDATA\Programs\SlotPilot"
$data = "$env:APPDATA\SlotPilot"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\SlotPilot.lnk"
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$url = 'http://127.0.0.1:18085'
$env:SLOTPILOT_ADDR = '127.0.0.1:18085'

function Step($text) { Write-Host "`n== $text" }
function Check($condition, $text) {
    if ($condition) { return }
    Get-ChildItem "$work\*.log", "$data\logs\*" -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Host "--- $_"; Get-Content $_ -Tail 60 | Write-Host }
    throw "FAILED: $text"
}
$count = 0
function Invoke-Quiet($program, [string[]] $more) {
    $script:count++
    $log = "$work\$($script:count).log"
    $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$log") + $more
    # Not -Wait, which also waits for what the program leaves running.
    $process = Start-Process $program -ArgumentList $arguments -PassThru
    $null = $process.Handle
    if (-not $process.WaitForExit(300000)) { Check $false "$program does not end" }
    Write-Host "$(Split-Path -Leaf $program) $more ended with $($process.ExitCode)"
    $process.ExitCode
}
function Wait-Until($seconds, [scriptblock] $condition) {
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until) {
        if (& $condition) { return $true }
        Start-Sleep -Milliseconds 250
    }
    $false
}
function Wait-Service {
    $up = Wait-Until 30 {
        try { (Invoke-WebRequest "$url/" -TimeoutSec 5).Content -match '<title>SlotPilot</title>' }
        catch { $false }
    }
    Check $up 'no service answers'
}
# How many of the two programs run.
function Get-Running {
    (Get-Process slotpilot-tray, slotpilot-server -ErrorAction SilentlyContinue | Measure-Object).Count
}
# `--quit` returns once the service has ended and the tray is done; its
# process takes a moment longer to take the icon away and to go.
function Check-Ended {
    Check (Wait-Until 10 { (Get-Running) -eq 0 }) 'SlotPilot still runs'
}
function Get-Autostart {
    (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).PSObject.Properties |
        Where-Object Name -EQ 'SlotPilot' | ForEach-Object Value
}
function Send-Command($command) {
    Invoke-RestMethod "$url/api/commands" -Method Post -WebSession $session `
        -ContentType 'application/json' -Body ($command | ConvertTo-Json) | Out-Null
}

Step 'install'
Check (-not (Test-Path $data)) "$data exists: not a throwaway machine"
Check ((Invoke-Quiet $setup) -eq 0) 'the installer failed'
foreach ($file in 'slotpilot-tray.exe', 'slotpilot-server.exe', 'LICENSE.txt', 'README.md',
    'third-party\libheif-js-LICENSE.txt', 'unins000.exe') {
    Check (Test-Path "$app\$file") "no $file"
}
Check (Test-Path $shortcut) 'no entry in the Start menu'
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
Check ($target -eq "$app\slotpilot-tray.exe") "the Start menu starts $target"
Check ($null -eq (Get-Autostart)) 'autostart was switched on'
Check ((Get-Running) -eq 0) 'a silent installation started SlotPilot'
Check ((& "$app\slotpilot-tray.exe" --version | Out-String).Trim() -match '^slotpilot-tray \d') 'no version'
foreach ($program in 'slotpilot-tray.exe', 'slotpilot-server.exe') {
    $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes("$app\$program"))
    Check ($text -notmatch '(?i)vcruntime140\.dll') "$program needs the Visual C++ runtime"
}

Step 'start'
Start-Process $shortcut
Wait-Service
Check ((Get-Running) -eq 2) 'not both programs run'
Check (Test-Path "$data\slotpilot.db") "no data in $data"

Step 'upgrade while it runs, with autostart ticked'
Set-Content "$app\README.md" 'old'
Check ((Invoke-Quiet $setup '/TASKS=autostart') -eq 0) 'the upgrade failed'
Check-Ended
Check ((Get-Item "$app\README.md").Length -gt 1000) 'the files were not replaced'
Check (Test-Path "$data\slotpilot.db") 'the data is gone'
$expected = "`"$app\slotpilot-tray.exe`" --autostart"
Check ((Get-Autostart) -ceq $expected) "autostart is $(Get-Autostart)"
Check ((Get-Item $runKey).GetValueKind('SlotPilot') -eq 'String') 'the wrong kind of value'

Step 'upgrade again: autostart stays on'
Check ((Invoke-Quiet $setup) -eq 0) 'the upgrade failed'
Check ((Get-Autostart) -ceq $expected) "autostart is $(Get-Autostart)"

Step 'a service started by hand keeps the installer from going on'
$server = Start-Process "$app\slotpilot-server.exe" -ArgumentList '--no-browser' -PassThru -WindowStyle Hidden
Wait-Service
Check ((Invoke-Quiet $setup) -ne 0) 'installed over a running service'
Check (-not $server.HasExited) 'the service was ended'
$server.Kill()
$server.WaitForExit()

Step 'so does a run under way (the tray asks, nobody answers)'
Start-Process "$app\slotpilot-tray.exe" '--autostart'
Wait-Service
Invoke-RestMethod "$url/api/setup" -Method Post -SessionVariable session -ContentType 'application/json' `
    -Body '{"name":"anna","password":"correct horse"}' | Out-Null
Send-Command @{ type = 'select_kind'; kind = 'practice' }
Send-Command @{ type = 'start' }
$busy = Wait-Until 20 { (Invoke-RestMethod "$url/api/service" -WebSession $session).busy }
Check $busy 'no run is under way'
Start-Sleep 1
Check ((Invoke-Quiet $setup) -ne 0) 'installed during a run'
Check ((Get-Running) -eq 2) 'SlotPilot was ended during a run'
Check ((Invoke-Quiet "$app\unins000.exe") -ne 0) 'uninstalled during a run'
Check ((Get-Running) -eq 2) 'SlotPilot was ended during a run'
Check (Test-Path "$app\slotpilot-server.exe") 'the uninstaller deleted the service'

Step 'the tray crashes: the service ends by itself'
Get-Process slotpilot-tray | Stop-Process -Force
Check (Wait-Until 25 { (Get-Running) -eq 0 }) 'the service outlived the tray'

Step 'uninstall while it runs'
Start-Process "$app\slotpilot-tray.exe" '--autostart'
Wait-Service
Check ((Invoke-Quiet "$app\unins000.exe") -eq 0) 'the uninstaller failed'
# The uninstaller goes on in a copy of itself.
Check (Wait-Until 60 { -not (Test-Path $app) }) "left in ${app}: $(Get-ChildItem $app -ErrorAction SilentlyContinue)"
Check-Ended
Check (-not (Test-Path $shortcut)) 'still in the Start menu'
Check ($null -eq (Get-Autostart)) 'autostart is still on'
Check (Test-Path "$data\slotpilot.db") 'the data is gone'

Step 'the archive'
Expand-Archive $zip $work
$folder = (Get-Item "$work\slotpilot-v*").FullName
$env:SLOTPILOT_DATA_DIR = "$work\data"
Start-Process "$folder\slotpilot-tray.exe" '--autostart'
Wait-Service
$quit = Start-Process "$folder\slotpilot-tray.exe" '--quit' -PassThru -Wait
Check ($quit.ExitCode -eq 0) '--quit failed'
Check-Ended

Write-Host "`nall fine"
