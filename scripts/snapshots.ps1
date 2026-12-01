# Phase 0, interactive: simultaneous sensor cross-checks and per-mode snapshots.
# Run elevated and VISIBLE (see launch-snapshots.ps1): the script asks the user
# to switch modes in the OEM console. READ-ONLY: the uwctl build has no write path.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = "Continue"
# Windows PowerShell 5.1 decodes native output with the console code page; uwctl prints UTF-8.
$OutputEncoding = [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$py = Join-Path $PSScriptRoot "pairs2grid.py"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
Start-Transcript -Path (Join-Path $OutDir "snapshots.log") -Append | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"

function Read-Reg([int]$addr) {
  $line = & $Exe raw read ("0x{0:X}" -f $addr)
  if ($line -match '= (0x[0-9A-Fa-f]+)') { return $matches[1] } else { return "??" }
}
function Dump([string]$name, [int]$from, [int]$to) {
  & $Exe raw dump ("0x{0:X}" -f $from) ("0x{0:X}" -f $to) --format pairs --out (Join-Path $OutDir "$name.txt") | Out-Null
  "  exit $LASTEXITCODE  -> $name.txt"
}
function Pause-For([string]$text) {
  Write-Host ""
  Write-Host "=============================================================="
  Write-Host $text -ForegroundColor Yellow
  Write-Host "=============================================================="
  [void](Read-Host "完成后回到这个窗口，按回车继续")
}
function XCheck([int]$i) {
  $smi = (& "C:\Windows\System32\nvidia-smi.exe" --query-gpu=temperature.gpu,power.draw --format=csv,noheader) -join " "
  $tz = (Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature | ForEach-Object { "{0:n1}" -f ($_.CurrentTemperature / 10 - 273.15) }) -join ", "
  $st = (& $Exe status) -join "`n  "
  ""
  "--- cross-check $i  (taken back to back) ---"
  "  nvidia-smi GPU temp / power : $smi"
  "  ACPI thermal zones (C)      : $tz"
  "  uwctl status:"
  "  $st"
  Dump ("xcheck-$stamp-$i-sensors") 0x440 0x46F
  Dump ("xcheck-$stamp-$i-status") 0x75B 0x75C
}
function Snap([string]$tag) {
  $fm = Read-Reg 0x751
  $pl = "{0} {1} {2} {3}" -f (Read-Reg 0x783), (Read-Reg 0x784), (Read-Reg 0x785), (Read-Reg 0x786)
  ""
  "--- snapshot $tag : FAN_MODE $fm ; PL1 PL2 PL4 TCC = $pl ---"
  Dump ("snap-$stamp-$tag-control") 0x700 0x7FF
  Dump ("snap-$stamp-$tag-fans") 0xF00 0xF7F
}

"elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"exe: $Exe  (sha256 " + (Get-FileHash $Exe -Algorithm SHA256).Hash + ")"
"stamp: $stamp"

"### part 1: sensor cross-check, three rounds 15 s apart"
for ($i = 1; $i -le 3; $i++) {
  XCheck $i
  if ($i -lt 3) { Start-Sleep -Seconds 15 }
}

"### part 2: per-mode snapshots"
Snap "A"
Pause-For "请打开原厂控制台，切换到【办公模式】（如果它还提供『静音模式』也先不要选）"
Start-Sleep -Seconds 8
Snap "B"
Pause-For "请在原厂控制台切换到【狂飙模式】。如果你的控制台里没有这个模式，直接按回车跳过"
Start-Sleep -Seconds 8
Snap "C"
Pause-For "请切回你平时用的那个模式（最初是哪个就切回哪个）"
Start-Sleep -Seconds 8
Snap "D"

"### part 3: differences between snapshots (control block; sensors excluded)"
foreach ($pair in @(@("A", "B"), @("A", "C"), @("B", "C"), @("A", "D"))) {
  $a = Join-Path $OutDir "snap-$stamp-$($pair[0])-control.txt"
  $b = Join-Path $OutDir "snap-$stamp-$($pair[1])-control.txt"
  ""
  "=== control block: $($pair[0]) -> $($pair[1]) ==="
  & python -I $py $a --diff $b
  $a = Join-Path $OutDir "snap-$stamp-$($pair[0])-fans.txt"
  $b = Join-Path $OutDir "snap-$stamp-$($pair[1])-fans.txt"
  "--- fan tables: $($pair[0]) -> $($pair[1]) ---"
  & python -I $py $a --diff $b
}
""
"snapshots finished. Files carry the stamp $stamp"
Stop-Transcript | Out-Null
[void](Read-Host "全部完成，按回车关闭这个窗口")
