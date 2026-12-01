# Runs the installer elevated with the given arguments and WAITS for it.
#   pwsh -NoProfile -File launch-setup.ps1 -Arguments "--silent"
#   pwsh -NoProfile -File launch-setup.ps1 -Arguments "--uninstall","--silent"
# The installer asks for administrator rights itself when started without;
# going through RunAs here keeps the console hidden.
param([string[]]$Arguments = @("--silent"))
$ErrorActionPreference = "Stop"
$setup = Join-Path (Split-Path $PSScriptRoot) "packaging\uwctl-setup\target\release\uwctl-setup.exe"
if (-not (Test-Path $setup)) { throw "build the installer first: $setup not found" }
try {
  $p = Start-Process -FilePath $setup -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList $Arguments
  "uwctl-setup $($Arguments -join ' ') exit code: " + $p.ExitCode
} catch {
  "LAUNCH FAILED: " + $_.Exception.Message
}
