# Installs the build in target\release with the installer, times two mode
# switches of a demo instance of the panel, and starts the installed panel.
# Run elevated with pwsh 7 (launch-install-and-time.ps1); one UAC prompt.
$ErrorActionPreference = "Continue"
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Split-Path $PSScriptRoot
$setup = Join-Path $root "packaging\uwctl-setup\target\release\uwctl-setup.exe"
$tray = Join-Path $root "target\release\uwctl-tray.exe"
$log = Join-Path $root "logs\tray-timing.log"
Start-Transcript -Path (Join-Path $root "logs\install-and-time.log") -Append | Out-Null
"pwsh $($PSVersionTable.PSVersion)  elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

"### install"
$p = Start-Process -FilePath $setup -ArgumentList "--silent" -PassThru -WindowStyle Hidden
$null = $p.WaitForExit(180000)
"installer exit code: $($p.ExitCode)"

"### timing: a demo instance (gaming at start, office at +3 s, gaming at +33 s, exit at +110 s)"
taskkill.exe /F /IM uwctl-tray.exe 2>&1 | Out-Null
Start-Sleep -Seconds 2
Remove-Item $log -ErrorAction SilentlyContinue
$p = Start-Process -FilePath $tray -ArgumentList @("--demo", "--quit-after", "110", "--log", "`"$log`"") -PassThru -WindowStyle Hidden
$null = $p.WaitForExit(170000)
"demo instance exit code: $($p.ExitCode)"
$lines = Get-Content $log
$lines | Where-Object { $_ -match "switching to|write finished|request" } | ForEach-Object { "  $_" }
# the time from "switching to" to the following "write finished"
$switches = @()
for ($i = 0; $i -lt $lines.Count; $i++) {
  if ($lines[$i] -match "^(?<t>\S+)Z switching to (?<m>\w+)") {
    $t0 = [datetime]::Parse($matches.t).ToUniversalTime(); $m = $matches.m
    for ($j = $i + 1; $j -lt $lines.Count; $j++) {
      if ($lines[$j] -match "^(?<t>\S+)Z write finished, ok (?<ok>\w+)") {
        $t1 = [datetime]::Parse($matches.t).ToUniversalTime()
        $switches += "{0}: {1:N1} s, ok {2}" -f $m, ($t1 - $t0), $matches.ok
        break
      }
    }
  }
}
"switch durations: " + ($switches -join " | ")

"### the installed panel again"
schtasks.exe /Run /TN uwctl-mode 2>&1 | Out-Null
Start-Sleep -Seconds 6
"uwctl-tray running: $([bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue))"
Stop-Transcript | Out-Null
