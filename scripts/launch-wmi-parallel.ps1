# Runs the wmi_parallel example elevated (one WMI connection per thread,
# reading the fan table), with its output in logs\wmi-parallel.txt, and
# WAITS for it. One UAC prompt.
#   cargo build --release -p uwctl --example wmi_parallel   first
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root "target\release\examples\wmi_parallel.exe"
$out = Join-Path $root "logs\wmi-parallel.txt"
if (-not (Test-Path $exe)) { throw "build first: $exe not found" }
Remove-Item $out -ErrorAction SilentlyContinue
try {
  $p = Start-Process -FilePath "cmd.exe" -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList "/c `"`"$exe`" > `"$out`" 2>&1`""
  "elevated wmi_parallel exit code: " + $p.ExitCode
  if (Test-Path $out) { Get-Content $out -Tail 6 }
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
