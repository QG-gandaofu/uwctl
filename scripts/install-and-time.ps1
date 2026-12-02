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
$lines | Where-Object { $_ -match "starting|switching to|write finished|request|reading" } | ForEach-Object { "  $_" }
# Every switch is measured from the moment the EC thread was free for it:
# the request, or the end of the read-out that followed the previous write
# when the request had to wait behind it. The start-up apply has no request
# line; a result that matches no queued request is that one and counts from
# "starting". (The log has whole seconds.)
function Stamp([string]$line) { [datetime]::Parse(([regex]::Match($line, "^(?<t>\S+)Z ")).Groups[1].Value).ToUniversalTime() }
$free = Stamp $lines[0]
$queue = [System.Collections.Generic.List[object]]::new()
$switches = @()
foreach ($line in $lines) {
  if ($line -match "Z request SetMode\((?<m>\w+)\)") {
    $queue.Add([pscustomobject]@{ t = Stamp $line; m = $matches.m })
  } elseif ($line -match "Z write finished, ok (?<ok>\w+): (?<m>\w+) mode applied") {
    $m = $matches.m; $ok = $matches.ok
    $at = -1
    for ($q = 0; $q -lt $queue.Count; $q++) { if ($queue[$q].m -eq $m) { $at = $q; break } }
    $from = $free
    $label = "$m (start-up apply)"
    if ($at -ge 0) {
      if ($queue[$at].t -gt $from) { $from = $queue[$at].t }
      $label = $m
      $queue.RemoveAt($at)
    }
    $switches += "{0}: {1:N0} s, ok {2}" -f $label, ((Stamp $line) - $from).TotalSeconds, $ok
    $free = Stamp $line
  } elseif ($line -match "Z reading:") {
    $free = Stamp $line
  }
}
"switch durations: " + ($switches -join " | ")

"### the installed panel again"
schtasks.exe /Run /TN uwctl-mode 2>&1 | Out-Null
Start-Sleep -Seconds 6
"uwctl-tray running: $([bool](Get-Process uwctl-tray -ErrorAction SilentlyContinue))"
Stop-Transcript | Out-Null
