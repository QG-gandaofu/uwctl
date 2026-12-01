# Starts oem-off.ps1 elevated and WAITS for it. One UAC prompt; the window
# is hidden, nothing else to do.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl.exe"
$out = Join-Path $root "docs\validation"
$script = Join-Path $PSScriptRoot "oem-off.ps1"
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"", "-Exe", "`"$exe`"", "-OutDir", "`"$out`""
  )
  "elevated oem-off session exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
