# Starts table-write.ps1 elevated and WAITS for it. One UAC prompt; the
# window is hidden, nothing else to do.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\uwctl.exe"
$out = Join-Path $root "docs\validation"
$script = Join-Path $PSScriptRoot "table-write.ps1"
$gaming = Join-Path $out "snap-20261130-153007-A-fans.txt"   # measured in the OEM console's Gaming mode
$office = Join-Path $out "snap-20261130-153007-B-fans.txt"  # measured in the OEM console's Office mode
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
try {
  $p = Start-Process -FilePath "pwsh.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$script`"",
    "-Exe", "`"$exe`"", "-OutDir", "`"$out`"",
    "-OemGamingTable", "`"$gaming`"", "-OemOfficeTable", "`"$office`""
  )
  "elevated table-write session exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
