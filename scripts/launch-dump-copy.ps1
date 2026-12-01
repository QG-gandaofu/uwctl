# Runs dump-copy.ps1 elevated with pwsh 7 and WAITS for it. One UAC prompt.
$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "dump-copy.ps1"
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"")
  "elevated dump copy exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
