# Runs setup-cycle.ps1 elevated with pwsh 7 and WAITS for it: one UAC prompt
# for the whole install / uninstall / install cycle.
$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "setup-cycle.ps1"
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"")
  "elevated setup cycle exit code (0 = all checks passed): " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
