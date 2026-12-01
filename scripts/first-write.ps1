# Phase 1: the first EC writes. Run elevated (launch-firstwrite.ps1); no
# interaction needed besides the UAC prompt.
#
#   snapshot 0 (OEM console running)
#   dry runs, then a --yes attempt that must be refused while the OEM console runs
#   stop the OEM service + worker   -> snapshot 1
#   boost on, boost off
#   switch to the other mode        -> snapshot 2
#   switch back to the initial mode -> snapshot 3
#   restart the OEM service         -> snapshot 4
#
# A try/finally restores the initial mode and restarts the OEM service even
# when something in between fails.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$py = Join-Path $PSScriptRoot "pairs2grid.py"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "first-write.log") -Append | Out-Null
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
  "  FAN_MODE {0}  STATUS_768 {1}  AP_EXIST {2}  PL1 PL2 PL4 {3} {4} {5}  FAN_CTRL {6} {7}  BALANCED {8} {9}" -f (Read-Reg 0x751), (Read-Reg 0x768), (Read-Reg 0x741), (Read-Reg 0x783), (Read-Reg 0x784), (Read-Reg 0x785), (Read-Reg 0x7C5), (Read-Reg 0x7C6), (Read-Reg 0x726), (Read-Reg 0x727)
}
function Snap([string]$tag, [switch]$WithFans) {
  ""
  "--- snapshot $tag ---"
  KeyRegs
  (& $Exe status) | ForEach-Object { "  $_" }
  & $Exe raw dump 0x700 0x7FF --format pairs --out (Join-Path $OutDir "fw-$stamp-$tag-control.txt") | Out-Null
  if ($WithFans) { & $Exe raw dump 0xF00 0xF7F --format pairs --out (Join-Path $OutDir "fw-$stamp-$tag-fans.txt") | Out-Null }
  "  saved fw-$stamp-$tag-*"
}
function ServiceState { $s = Get-Service GCUBridge; "$($s.Status)" }
function WorkerRunning { [bool](Get-Process GCUService -ErrorAction SilentlyContinue) }

"elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"exe: $Exe  (sha256 " + (Get-FileHash $Exe -Algorithm SHA256).Hash + ")"
"stamp: $stamp"
$startMode = [Convert]::ToInt32((Read-Reg 0x751), 16)
$startName = if ($startMode -band 0x80) { "office" } else { "gaming" }
$otherName = if ($startMode -band 0x80) { "gaming" } else { "office" }
"initial FAN_MODE 0x{0:X2} -> treated as {1}; the test switches to {2} and back" -f $startMode, $startName, $otherName
$switched = $false

try {
  "service GCUBridge: $(ServiceState); worker running: $(WorkerRunning)"
  Snap "0-before"

  "### dry runs (no --yes): nothing is written"
  Run "fw-$stamp-dry-boost" @("boost", "on")
  Run "fw-$stamp-dry-mode" @("mode", $otherName)

  "### --yes while the OEM console runs: must be refused"
  Run "fw-$stamp-refused" @("boost", "on", "--yes")
  "FAN_MODE after the refused attempt: $(Read-Reg 0x751)"

  "### stopping the OEM console for the test"
  Stop-Service GCUBridge -Force -ErrorAction Continue
  Get-Process GCUService, OSDTpDetect -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction Continue
  $deadline = (Get-Date).AddSeconds(20)
  while ((Get-Service GCUBridge).Status -ne "Stopped" -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 8
  "service GCUBridge: $(ServiceState); worker running: $(WorkerRunning)"
  Snap "1-oem-stopped" -WithFans

  "### step A: Fan Boost on"
  Run "fw-$stamp-boost-on" @("boost", "on", "--yes")
  Start-Sleep -Seconds 2
  (& $Exe status) | ForEach-Object { "  $_" }
  "### step A: Fan Boost off"
  Run "fw-$stamp-boost-off" @("boost", "off", "--yes")
  Start-Sleep -Seconds 5
  (& $Exe status) | ForEach-Object { "  $_" }
  "FAN_MODE after step A: $(Read-Reg 0x751)"

  "### step B: switch to $otherName"
  Run "fw-$stamp-mode-$otherName" @("mode", $otherName, "--yes")
  $switched = $true
  Start-Sleep -Seconds 6
  Snap "2-other" -WithFans

  "### step C: back to $startName"
  Run "fw-$stamp-mode-$startName" @("mode", $startName, "--yes")
  $switched = $false
  Start-Sleep -Seconds 6
  Snap "3-back" -WithFans
}
finally {
  ""
  "### cleanup"
  if ($switched) {
    "restoring the initial mode first"
    & $Exe mode $startName --yes --coexist --out (Join-Path $OutDir "fw-$stamp-restore.txt")
    "exit code: $LASTEXITCODE"
  }
  if ((Get-Service GCUBridge).Status -ne "Running") {
    "restarting the OEM console"
    Start-Service GCUBridge -ErrorAction Continue
    Start-Sleep -Seconds 12
  }
  "service GCUBridge: $(ServiceState); worker running: $(WorkerRunning)"
  Snap "4-after"
}

"### differences (control block; 0x75B/0x75C/0x70A/0x70F/0x71A..0x71F vary with time)"
foreach ($pair in @(@("0-before", "1-oem-stopped"), @("1-oem-stopped", "2-other"), @("2-other", "3-back"), @("1-oem-stopped", "3-back"), @("0-before", "4-after"))) {
  ""
  "=== control block: $($pair[0]) -> $($pair[1]) ==="
  & python -I $py (Join-Path $OutDir "fw-$stamp-$($pair[0])-control.txt") --diff (Join-Path $OutDir "fw-$stamp-$($pair[1])-control.txt")
}
foreach ($pair in @(@("1-oem-stopped", "2-other"), @("2-other", "3-back"))) {
  "--- fan tables: $($pair[0]) -> $($pair[1]) ---"
  & python -I $py (Join-Path $OutDir "fw-$stamp-$($pair[0])-fans.txt") --diff (Join-Path $OutDir "fw-$stamp-$($pair[1])-fans.txt")
}
""
"finished. Files carry the stamp $stamp"
Stop-Transcript | Out-Null
