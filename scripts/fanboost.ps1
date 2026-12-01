# Phase 0, interactive: observe what the OEM fan key (next to the power button)
# changes in the EC, and which WMI event it emits. Run elevated and VISIBLE.
# READ-ONLY: the uwctl build has no write path; the only actor is the user
# pressing the key.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$py = Join-Path $PSScriptRoot "pairs2grid.py"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "fanboost.log") -Append | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"

function Read-Reg([int]$addr) {
  $line = & $Exe raw read ("0x{0:X}" -f $addr)
  if ($line -match '= (0x[0-9A-Fa-f]+)') { return $matches[1] } else { return "??" }
}
function Dump([string]$name, [int]$from, [int]$to) {
  & $Exe raw dump ("0x{0:X}" -f $from) ("0x{0:X}" -f $to) --format pairs --out (Join-Path $OutDir "$name.txt") | Out-Null
  "  exit $LASTEXITCODE  -> $name.txt"
}
function Key-Regs {
  "  FAN_MODE {0}  STATUS_768 {1}  duty cpu {2} gpu {3}  fixed-duty {4} {5}  FAN_CTRL {6} {7}" -f (Read-Reg 0x751), (Read-Reg 0x768), (Read-Reg 0x75B), (Read-Reg 0x75C), (Read-Reg 0x759), (Read-Reg 0x75A), (Read-Reg 0x7C5), (Read-Reg 0x7C6)
}
function Pause-For([string]$text) {
  Write-Host ""
  Write-Host "=============================================================="
  Write-Host $text -ForegroundColor Yellow
  Write-Host "=============================================================="
  [void](Read-Host "完成后回到这个窗口，按回车继续")
}
function Snap([string]$tag) {
  ""
  "--- snapshot $tag ---"
  Key-Regs
  (& $Exe status) | ForEach-Object { "  $_" }
  Dump ("fb-$stamp-$tag-control") 0x700 0x7FF
  Dump ("fb-$stamp-$tag-fans") 0xF00 0xF7F
}

# Collect the EC's own WMI events while the key is pressed.
$global:uwecEvents = New-Object System.Collections.ArrayList
$listening = $false
try {
  Register-CimIndicationEvent -Namespace root/wmi -Query "SELECT * FROM AcpiTest_EventULong" -SourceIdentifier "uwec-events" -Action {
    $null = $global:uwecEvents.Add([pscustomobject]@{ time = (Get-Date); instance = $Event.SourceEventArgs.NewEvent.InstanceName; value = $Event.SourceEventArgs.NewEvent.ULong })
  } -ErrorAction Stop | Out-Null
  $listening = $true
  "listening for AcpiTest_EventULong events"
} catch {
  "could not listen for WMI events: $($_.Exception.Message)"
}

"elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"stamp: $stamp"

Snap "idle"
Pause-For "请按一下电源键旁边的 OEM 风扇键，让风扇全速转动。风扇转起来后，回到这个窗口按回车"
Start-Sleep -Seconds 3
Snap "boost"
"--- fans while boosted, 3 samples 4 s apart ---"
for ($i = 1; $i -le 3; $i++) { (& $Exe status) | Where-Object { $_ -match 'CPU|GPU' } | ForEach-Object { "  $_" }; if ($i -lt 3) { Start-Sleep -Seconds 4 } }
Pause-For "请再按一下 OEM 风扇键，让风扇恢复到正常转速，然后回到这个窗口按回车"
Start-Sleep -Seconds 10
Snap "back"

""
"### WMI events seen (AcpiTest_EventULong):"
if ($listening) {
  "  count: " + $global:uwecEvents.Count
  foreach ($e in $global:uwecEvents) { "  {0:HH:mm:ss}  ULong = 0x{1:X2}  ({1})  [{2}]" -f $e.time, $e.value, $e.instance }
  Unregister-Event -SourceIdentifier "uwec-events" -ErrorAction SilentlyContinue
}

"### differences"
$idle = "fb-$stamp-idle"; $boost = "fb-$stamp-boost"; $back = "fb-$stamp-back"
foreach ($pair in @(@($idle, $boost), @($boost, $back), @($idle, $back))) {
  ""
  "=== control block: $($pair[0]) -> $($pair[1]) ==="
  & python -I $py (Join-Path $OutDir "$($pair[0])-control.txt") --diff (Join-Path $OutDir "$($pair[1])-control.txt")
  "--- fan tables: $($pair[0]) -> $($pair[1]) ---"
  & python -I $py (Join-Path $OutDir "$($pair[0])-fans.txt") --diff (Join-Path $OutDir "$($pair[1])-fans.txt")
}
""
"finished. Files carry the stamp $stamp"
Stop-Transcript | Out-Null
[void](Read-Host "全部完成，按回车关闭这个窗口")
