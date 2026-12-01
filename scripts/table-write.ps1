# Phase 1: verify that `uwctl mode` loads the OEM's fan-curve tables. Run
# elevated (launch-table-write.ps1); no interaction needed.
#
#   snapshot 0 with the OEM console running
#   stop the OEM service + worker      -> snapshot 1
#   uwctl mode <other>  --yes          -> snapshot 2, compared byte for byte
#                                         with the OEM's table for that mode
#   uwctl mode <initial> --yes         -> snapshot 3, compared likewise
#   restart the OEM service            -> snapshot 4
#
# A try/finally restores the initial mode and restarts the OEM service even
# when something in between fails.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [Parameter(Mandatory = $true)][string]$OemGamingTable,
  [Parameter(Mandatory = $true)][string]$OemOfficeTable
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$py = Join-Path $PSScriptRoot "pairs2grid.py"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "table-write.log") -Append | Out-Null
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
function KeyRegs {
  "  FAN_MODE {0}  STATUS_768 {1}  PL1 PL2 PL4 {2} {3} {4}  FAN_CTRL {5} {6}" -f (Read-Reg 0x751), (Read-Reg 0x768), (Read-Reg 0x783), (Read-Reg 0x784), (Read-Reg 0x785), (Read-Reg 0x7C5), (Read-Reg 0x7C6)
}
function Snap([string]$tag, [switch]$WithControl) {
  ""
  "--- snapshot $tag ---"
  KeyRegs
  (& $Exe status) | Where-Object { $_ -notmatch 'gpu \(driver\)' } | ForEach-Object { "  $_" }
  & $Exe raw dump 0xF00 0xF5F --format pairs --out (Join-Path $OutDir "tw-$stamp-$tag-fans.txt") | Out-Null
  if ($WithControl) { & $Exe raw dump 0x700 0x7FF --format pairs --out (Join-Path $OutDir "tw-$stamp-$tag-control.txt") | Out-Null }
  "  saved tw-$stamp-$tag-fans.txt"
}
function ServiceState { $s = Get-Service GCUBridge; "$($s.Status)" }
function WorkerRunning { [bool](Get-Process GCUService -ErrorAction SilentlyContinue) }
function Compare-Table([string]$tag, [string]$oemTable) {
  "--- table in snapshot $tag against the OEM's own table ($(Split-Path $oemTable -Leaf)) ---"
  & python -I $py (Join-Path $OutDir "tw-$stamp-$tag-fans.txt") --diff $oemTable
}

"elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"exe: $Exe  (sha256 " + (Get-FileHash $Exe -Algorithm SHA256).Hash + ")"
"stamp: $stamp"
"OEM tables to compare with:"
"  gaming: $OemGamingTable (exists: $(Test-Path $OemGamingTable))"
"  office: $OemOfficeTable (exists: $(Test-Path $OemOfficeTable))"
$startMode = [Convert]::ToInt32((Read-Reg 0x751), 16)
$startName = if ($startMode -band 0x80) { "office" } else { "gaming" }
$otherName = if ($startMode -band 0x80) { "gaming" } else { "office" }
$otherTable = if ($otherName -eq "office") { $OemOfficeTable } else { $OemGamingTable }
$startTable = if ($startName -eq "office") { $OemOfficeTable } else { $OemGamingTable }
"initial FAN_MODE 0x{0:X2} -> treated as {1}; the test switches to {2} and back" -f $startMode, $startName, $otherName
$switched = $false

try {
  "service GCUBridge: $(ServiceState); worker running: $(WorkerRunning)"
  Snap "0-before" -WithControl
  Compare-Table "0-before" $startTable

  "### dry run (no --yes): nothing is written"
  Run "tw-$stamp-dry" @("mode", $otherName)

  "### stopping the OEM console for the test"
  Stop-Service GCUBridge -Force -ErrorAction Continue
  Get-Process GCUService, OSDTpDetect -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction Continue
  $deadline = (Get-Date).AddSeconds(20)
  while ((Get-Service GCUBridge).Status -ne "Stopped" -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 8
  "service GCUBridge: $(ServiceState); worker running: $(WorkerRunning)"
  Snap "1-oem-stopped" -WithControl

  "### step A: uwctl mode $otherName (loads the OEM's $otherName table)"
  Run "tw-$stamp-mode-$otherName" @("mode", $otherName, "--yes")
  $switched = $true
  Start-Sleep -Seconds 6
  Snap "2-other" -WithControl
  Compare-Table "2-other" $otherTable

  "### step B: uwctl mode $startName (loads the OEM's $startName table)"
  Run "tw-$stamp-mode-$startName" @("mode", $startName, "--yes")
  $switched = $false
  Start-Sleep -Seconds 6
  Snap "3-back" -WithControl
  Compare-Table "3-back" $startTable
}
finally {
  ""
  "### cleanup"
  if ($switched) {
    "restoring the initial mode first"
    & $Exe mode $startName --yes --coexist --out (Join-Path $OutDir "tw-$stamp-restore.txt")
    "exit code: $LASTEXITCODE"
  }
  if ((Get-Service GCUBridge).Status -ne "Running") {
    "restarting the OEM console"
    Start-Service GCUBridge -ErrorAction Continue
    Start-Sleep -Seconds 12
  }
  "service GCUBridge: $(ServiceState); worker running: $(WorkerRunning)"
  Snap "4-after" -WithControl
}

"### control-block differences (0x75B/0x75C/0x70A/0x70F/0x71x vary with time)"
foreach ($pair in @(@("1-oem-stopped", "2-other"), @("2-other", "3-back"), @("0-before", "4-after"))) {
  ""
  "=== control block: $($pair[0]) -> $($pair[1]) ==="
  & python -I $py (Join-Path $OutDir "tw-$stamp-$($pair[0])-control.txt") --diff (Join-Path $OutDir "tw-$stamp-$($pair[1])-control.txt")
}
""
"finished. Files carry the stamp $stamp"
Stop-Transcript | Out-Null
