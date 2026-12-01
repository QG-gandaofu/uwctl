# Phase 1: the EC after a reboot during which the OEM console never ran.
# Run elevated with pwsh 7 (launch-after-reboot.ps1); no interaction needed.
#
#   0  state as the EC woke up: is the "application present" bit clear, what
#      did the EC make of power limits, mode and fan table on its own
#   A  boost on / off
#   B  mode <other> / back, fan tables compared with the OEM's byte for byte
#   C  re-checks 30 s, 90 s and 210 s later: does the EC keep the values
#      without a control application being "present"; does the OEM console
#      come back by itself
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [Parameter(Mandatory = $true)][string]$OemGamingTable,
  [Parameter(Mandatory = $true)][string]$OemOfficeTable,
  # the test is only valid in a boot that began after the OEM service was stopped
  [Parameter(Mandatory = $true)][datetime]$BootedAfter
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$py = Join-Path $PSScriptRoot "pairs2grid.py"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "after-reboot.log") -Append | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"

function Read-Reg([int]$addr) {
  $line = & $Exe raw read ("0x{0:X}" -f $addr)
  if ($line -match '= (0x[0-9A-Fa-f]+)') { return $matches[1] } else { return "??" }
}
function Run([string]$name, [string[]]$UwArgs) {
  ""
  "=== uwctl $($UwArgs -join ' ') ==="
  & $Exe @UwArgs --out (Join-Path $OutDir "$name.txt")
  "exit code: $LASTEXITCODE"
}
function OemState {
  $s = Get-Service GCUBridge
  "service GCUBridge: $($s.Status) / $($s.StartType); worker: $([bool](Get-Process GCUService -ErrorAction SilentlyContinue)); tray: $([bool](Get-Process SystrayComponent -ErrorAction SilentlyContinue))"
}
function KeyRegs {
  "  FAN_MODE {0}  STATUS_768 {1}  AP_EXIST {2}  PL1 PL2 PL4 {3} {4} {5}  FAN_CTRL {6} {7}  BATTERY_MODE {8}  LIGHTBAR {9}  BALANCED {10} {11}" -f (Read-Reg 0x751), (Read-Reg 0x768), (Read-Reg 0x741), (Read-Reg 0x783), (Read-Reg 0x784), (Read-Reg 0x785), (Read-Reg 0x7C5), (Read-Reg 0x7C6), (Read-Reg 0x7A6), (Read-Reg 0x748), (Read-Reg 0x726), (Read-Reg 0x727)
}
function Status {
  (& $Exe status) | Where-Object { $_ -notmatch 'gpu \(driver\)' } | ForEach-Object { "  $_" }
}
function Snap([string]$tag, [switch]$WithControl) {
  ""
  "--- snapshot $tag ---"
  KeyRegs
  Status
  & $Exe raw dump 0xF00 0xF5F --format pairs --out (Join-Path $OutDir "ar-$stamp-$tag-fans.txt") | Out-Null
  if ($WithControl) { & $Exe raw dump 0x700 0x7FF --format pairs --out (Join-Path $OutDir "ar-$stamp-$tag-control.txt") | Out-Null }
  "  saved ar-$stamp-$tag-fans.txt"
}
function Compare-Table([string]$tag, [string]$oemTable) {
  "--- table in snapshot $tag against the OEM's own table ($(Split-Path $oemTable -Leaf)), 0xF00..0xF5F only ---"
  & python -I $py (Join-Path $OutDir "ar-$stamp-$tag-fans.txt") --diff $oemTable --only 0xF00-0xF5F
}

"pwsh $($PSVersionTable.PSVersion)  elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"exe: $Exe  (sha256 " + (Get-FileHash $Exe -Algorithm SHA256).Hash + ")"
"stamp: $stamp"
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
"boot: $boot"
if ($boot -le $BootedAfter) {
  "STOP: this boot began before $BootedAfter, so the OEM service was running in it (a blocked restart or a Fast Startup 'shut down' keeps the old boot). Use Restart and run again."
  Stop-Transcript | Out-Null
  exit 2
}
OemState

"### 0: the EC as it woke up (the OEM console never ran in this boot)"
& $Exe id
Snap "0-boot" -WithControl
Compare-Table "0-boot" $OemGamingTable
$startMode = [Convert]::ToInt32((Read-Reg 0x751), 16)
$startName = if ($startMode -band 0x80) { "office" } else { "gaming" }
$otherName = if ($startMode -band 0x80) { "gaming" } else { "office" }
$otherTable = if ($otherName -eq "office") { $OemOfficeTable } else { $OemGamingTable }
$startTable = if ($startName -eq "office") { $OemOfficeTable } else { $OemGamingTable }
"initial FAN_MODE 0x{0:X2} -> treated as {1}; the test switches to {2} and back" -f $startMode, $startName, $otherName

"### A: boost on"
Run "ar-$stamp-boost-on" @("boost", "on", "--yes")
Start-Sleep -Seconds 2
Status
"### A: boost off"
Run "ar-$stamp-boost-off" @("boost", "off", "--yes")
Start-Sleep -Seconds 5
Status
OemState

"### B: mode $otherName"
Run "ar-$stamp-mode-$otherName" @("mode", $otherName, "--yes")
Start-Sleep -Seconds 6
Snap "2-other" -WithControl
Compare-Table "2-other" $otherTable
"### B: back to $startName"
Run "ar-$stamp-mode-$startName" @("mode", $startName, "--yes")
Start-Sleep -Seconds 6
Snap "3-back" -WithControl
Compare-Table "3-back" $startTable

"### C: does the EC keep everything without a control application present?"
$waited = 0
foreach ($target in 30, 90, 210) {
  Start-Sleep -Seconds ($target - $waited)
  $waited = $target
  "--- +$target s ---"
  KeyRegs
  Status
  OemState
}

"### control-block differences (0x75B/0x75C/0x70A/0x70F/0x71x vary with time)"
foreach ($pair in @(@("0-boot", "2-other"), @("2-other", "3-back"), @("0-boot", "3-back"))) {
  ""
  "=== control block: $($pair[0]) -> $($pair[1]) ==="
  & python -I $py (Join-Path $OutDir "ar-$stamp-$($pair[0])-control.txt") --diff (Join-Path $OutDir "ar-$stamp-$($pair[1])-control.txt")
}
""
"finished. Files carry the stamp $stamp"
Stop-Transcript | Out-Null
