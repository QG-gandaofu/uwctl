# Runs install-and-time.ps1 elevated with pwsh 7 and WAITS for it. One UAC prompt.
$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "install-and-time.ps1"
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"")
  "elevated install-and-time exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
