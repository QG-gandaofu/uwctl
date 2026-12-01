# Phase 1, step 1 of the "OEM console off" test: take the OEM console out of
# the boot path WITHOUT rebooting. Reversible with
#   Set-Service GCUBridge -StartupType Automatic; Start-Service GCUBridge
# Run elevated (launch-oem-off.ps1); no interaction needed.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "oem-off.log") -Append | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"

function Read-Reg([int]$addr) {
  $line = & $Exe raw read ("0x{0:X}" -f $addr)
  if ($line -match '= (0x[0-9A-Fa-f]+)') { return $matches[1] } else { return "??" }
}
function ServiceState { $s = Get-Service GCUBridge; "$($s.Status) / $($s.StartType)" }
function WorkerRunning { [bool](Get-Process GCUService -ErrorAction SilentlyContinue) }

"elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"exe: $Exe  (sha256 " + (Get-FileHash $Exe -Algorithm SHA256).Hash + ")"
"stamp: $stamp"
"service before: $(ServiceState); worker running: $(WorkerRunning)"

"### could the OEM console come back by itself?"
"--- service configuration ---"
sc.exe qc GCUBridge
"--- start triggers (none listed = no automatic trigger) ---"
sc.exe qtriggerinfo GCUBridge
"--- services whose binary lives in the OEM folder ---"
$bridge = (Get-CimInstance Win32_Service | Where-Object { $_.Name -eq "GCUBridge" }).PathName.Trim([char]34)
$root = Split-Path (Split-Path $bridge)
Get-CimInstance Win32_Service | Where-Object { $_.PathName -like "*$root*" } | Select-Object Name, State, StartMode | Format-Table -AutoSize | Out-String -Width 160
"--- logon startup entries mentioning the console ---"
Get-CimInstance Win32_StartupCommand | Where-Object { $_.Command -match "(?i)OEM|GCU|ControlCenter|GamingCenter" } | Select-Object Name, Command, Location | Format-List | Out-String -Width 200
"--- the console app's own logon tasks (appx manifest) ---"
$app = Get-AppxPackage ControlCenter3
if ($app) {
  $manifest = Join-Path $app.InstallLocation "AppxManifest.xml"
  ([xml](Get-Content $manifest -Raw)).Package.Applications.Application.Extensions.Extension | Where-Object { $_.Category -like "*startupTask*" } | ForEach-Object { "startupTask: $($_.OuterXml)" }
  "manifest checked: $manifest"
} else { "ControlCenter3 appx package not found" }

"### taking the OEM console out of the boot path"
Set-Service GCUBridge -StartupType Manual -ErrorAction Continue
Stop-Service GCUBridge -Force -ErrorAction Continue
Get-Process GCUService, OSDTpDetect -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction Continue
$deadline = (Get-Date).AddSeconds(20)
while ((Get-Service GCUBridge).Status -ne "Stopped" -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
Start-Sleep -Seconds 8
"service after: $(ServiceState); worker running: $(WorkerRunning)"

"### baseline before the reboot"
"  FAN_MODE {0}  STATUS_768 {1}  AP_EXIST {2}  PL1 PL2 PL4 {3} {4} {5}  FAN_CTRL {6} {7}  BATTERY_MODE {8}  LIGHTBAR {9}" -f (Read-Reg 0x751), (Read-Reg 0x768), (Read-Reg 0x741), (Read-Reg 0x783), (Read-Reg 0x784), (Read-Reg 0x785), (Read-Reg 0x7C5), (Read-Reg 0x7C6), (Read-Reg 0x7A6), (Read-Reg 0x748)
(& $Exe status) | ForEach-Object { "  $_" }
& $Exe raw dump 0x700 0x7FF --format pairs --out (Join-Path $OutDir "oo-$stamp-prereboot-control.txt") | Out-Null
& $Exe raw dump 0xF00 0xF5F --format pairs --out (Join-Path $OutDir "oo-$stamp-prereboot-fans.txt") | Out-Null
"saved oo-$stamp-prereboot-*"
""
"done. The machine can now be rebooted; afterwards run scripts\launch-after-reboot.ps1"
Stop-Transcript | Out-Null
