# Starts snapshots.ps1 elevated and WAITS for it. One UAC prompt.
# The elevated window stays visible: the script asks you to switch modes in the
# OEM console and press Enter in that window.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl.exe"
$out = Join-Path $root "docs\validation"
$script = Join-Path $PSScriptRoot "snapshots.ps1"
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"", "-Exe", "`"$exe`"", "-OutDir", "`"$out`""
  )
  "elevated snapshots exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
