# Starts after-reboot.ps1 elevated with pwsh 7 and WAITS for it. One UAC prompt;
# the window is hidden, nothing else to do. If pwsh 7 cannot be elevated (and the
# prompt was not simply declined), the same script runs under Windows PowerShell.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl.exe"
$out = Join-Path $root "docs\validation"
$script = Join-Path $PSScriptRoot "after-reboot.ps1"
$gaming = Join-Path $out "snap-20261130-153007-A-fans.txt"   # measured in the OEM console's Gaming mode
$office = Join-Path $out "snap-20261130-153007-B-fans.txt"  # measured in the OEM console's Office mode
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
# 2026-12-01 09:13:40 is when GCUBridge was stopped; the EC must have booted since
$shellArgs = @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"",
  "-Exe", "`"$exe`"", "-OutDir", "`"$out`"",
  "-OemGamingTable", "`"$gaming`"", "-OemOfficeTable", "`"$office`"",
  "-BootedAfter", "2026-12-01T09:13:40"
)
foreach ($shell in "pwsh.exe", "powershell.exe") {
  try {
    $p = Start-Process -FilePath $shell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList $shellArgs
    "elevated ($shell) after-reboot session exit code: " + $p.ExitCode
    break
  } catch {
    "LAUNCH FAILED ($shell): " + $_.Exception.Message
    if ($_.Exception.Message -match "canceled by the user|cancelled by the user|取消") { break }
  }
}
