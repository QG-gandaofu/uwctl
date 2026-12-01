# Starts fanboost.ps1 elevated and WAITS for it. One UAC prompt. The elevated
# window stays visible: it asks you to press the OEM fan key.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl.exe"
$out = Join-Path $root "docs\validation"
$script = Join-Path $PSScriptRoot "fanboost.ps1"
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"", "-Exe", "`"$exe`"", "-OutDir", "`"$out`""
  )
  "elevated fan-key session exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
