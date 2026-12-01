# Copies the crash dumps out of C:\Windows (needs elevation) into a folder
# anyone can read, and records what is there.
#   pwsh -NoProfile -File launch-dump-copy.ps1
$ErrorActionPreference = "Continue"
$out = "E:\uwctl\logs\bsod"
New-Item -ItemType Directory -Path $out -Force | Out-Null
$lines = @()
$lines += "elevated: " + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
foreach ($path in "C:\Windows\Minidump", "C:\Windows\MEMORY.DMP", "C:\Windows\LiveKernelReports") {
  if (Test-Path $path) {
    $item = Get-Item $path
    if ($item.PSIsContainer) {
      $files = Get-ChildItem $path -Recurse -File -ErrorAction SilentlyContinue
      $lines += "$path : $($files.Count) file(s)"
      foreach ($f in $files) {
        $lines += ("  {0}  {1} bytes  {2:yyyy-MM-dd HH:mm:ss}" -f $f.FullName, $f.Length, $f.LastWriteTime)
        if ($f.Extension -eq ".dmp") { Copy-Item $f.FullName $out -Force -ErrorAction Continue }
      }
    } else {
      $lines += ("{0}  {1} bytes  {2:yyyy-MM-dd HH:mm:ss}" -f $path, $item.Length, $item.LastWriteTime)
      Copy-Item $path $out -Force -ErrorAction Continue
    }
  } else {
    $lines += "$path : not present"
  }
}
# Windows Error Reporting's record of the bug check, readable only elevated
wer:
$reports = Get-ChildItem "C:\ProgramData\Microsoft\Windows\WER\ReportArchive", "C:\ProgramData\Microsoft\Windows\WER\ReportQueue" -Directory -Filter "Kernel_19c_*" -ErrorAction SilentlyContinue
foreach ($r in $reports) {
  $lines += "WER report: $($r.FullName)"
  Get-ChildItem $r.FullName -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in ".wer", ".txt", ".xml", ".cab" } | ForEach-Object {
    Copy-Item $_.FullName $out -Force -ErrorAction Continue
    $lines += ("  copied {0} ({1} bytes)" -f $_.Name, $_.Length)
  }
}
$lines | Out-File (Join-Path $out "listing.txt") -Encoding utf8
