# Starts gputemp.ps1 elevated and WAITS for it. One UAC prompt, no other
# interaction.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl.exe"
$out = Join-Path $root "docs\validation"
$script = Join-Path $PSScriptRoot "gputemp.ps1"
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"", "-Exe", "`"$exe`"", "-OutDir", "`"$out`""
  )
  "elevated GPU-temperature session exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
