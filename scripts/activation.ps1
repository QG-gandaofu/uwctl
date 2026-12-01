# Phase 1b: the EC's activation bit (0x741 bit 0) in a boot without the OEM console.
# Run elevated with pwsh 7 (launch-activation.ps1); no interaction needed.
#
#   0  state, and a dry run of the mode switch (shows that activation comes first)
#   1  activation only: bit 0 set, then nothing else for 15 s. Control block and
#      fans before and after, to see what the bit does on its own
#   2  uwctl mode office and back to gaming, fan tables compared with the OEM's
#      byte for byte
#   C  re-checks 30 s, 90 s and 210 s later: do the power limits stay now, and
#      does the bit itself stay set
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [Parameter(Mandatory = $true)][string]$OemGamingTable,
  [Parameter(Mandatory = $true)][string]$OemOfficeTable,
  # only meaningful in a boot that began after the OEM service was stopped
  [Parameter(Mandatory = $true)][datetime]$BootedAfter
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$py = Join-Path $PSScriptRoot "pairs2grid.py"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "activation.log") -Append | Out-Null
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
function Snap([string]$tag) {
  ""
  "--- snapshot $tag ---"
  KeyRegs
  Status
  & $Exe raw dump 0xF00 0xF5F --format pairs --out (Join-Path $OutDir "act-$stamp-$tag-fans.txt") | Out-Null
  & $Exe raw dump 0x700 0x7FF --format pairs --out (Join-Path $OutDir "act-$stamp-$tag-control.txt") | Out-Null
  "  saved act-$stamp-$tag-fans.txt / -control.txt"
}
function Compare-Table([string]$tag, [string]$oemTable) {
  "--- table in snapshot $tag against the OEM's own table ($(Split-Path $oemTable -Leaf)), 0xF00..0xF5F only ---"
  & python -I $py (Join-Path $OutDir "act-$stamp-$tag-fans.txt") --diff $oemTable --only 0xF00-0xF5F | Select-Object -Last 1
}
function Diff-Control([string]$from, [string]$to) {
  ""
  "=== control block: $from -> $to ==="
  & python -I $py (Join-Path $OutDir "act-$stamp-$from-control.txt") --diff (Join-Path $OutDir "act-$stamp-$to-control.txt")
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

"### 0: state, and the dry run"
& $Exe id
Run "act-$stamp-dryrun" @("mode", "office")
Snap "0-before"

"### 1: activation only, then 15 s of nothing"
Run "act-$stamp-activate" @("activate", "--yes")
Start-Sleep -Seconds 15
KeyRegs
Status
Snap "1-activated"
Diff-Control "0-before" "1-activated"

"### 2: mode office"
Run "act-$stamp-mode-office" @("mode", "office", "--yes")
Start-Sleep -Seconds 6
Snap "2-office"
Compare-Table "2-office" $OemOfficeTable
"### 2: back to gaming"
Run "act-$stamp-mode-gaming" @("mode", "gaming", "--yes")
Start-Sleep -Seconds 6
Snap "3-gaming"
Compare-Table "3-gaming" $OemGamingTable
Diff-Control "1-activated" "3-gaming"

"### C: do the power limits stay now, and does the bit stay set?"
$waited = 0
foreach ($target in 30, 90, 210) {
  Start-Sleep -Seconds ($target - $waited)
  $waited = $target
  "--- +$target s ---"
  KeyRegs
  Status
  OemState
}

""
"finished. Files carry the stamp $stamp"
Stop-Transcript | Out-Null
