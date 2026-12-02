# Assembles the release files in dist\release\ from a finished build:
#   uwctl-setup-<version>-x86_64.exe   the installer (both programs inside)
#   uwctl-<version>-win64.zip          the two programs and the README, to run without installing
#   SHA256SUMS.txt
# Build first: the workspace with both write features, then packaging\uwctl-setup.
#   pwsh -NoProfile -File package-release.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$out = Join-Path $root "dist\release"
$stage = Join-Path $root "dist\stage"
New-Item -ItemType Directory -Path $out, $stage -Force | Out-Null
$setup = Join-Path $root "packaging\uwctl-setup\target\release\uwctl-setup.exe"
foreach ($f in $setup, (Join-Path $root "target\release\uwctl.exe"), (Join-Path $root "target\release\uwctl-tray.exe")) {
  if (-not (Test-Path $f)) { throw "build first: $f not found" }
}
$setupOut = Join-Path $out "uwctl-setup-$version-x86_64.exe"
Copy-Item $setup $setupOut -Force
Copy-Item (Join-Path $root "target\release\uwctl.exe"), (Join-Path $root "target\release\uwctl-tray.exe"), (Join-Path $root "README.md") $stage -Force
$zip = Join-Path $out "uwctl-$version-win64.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Remove-Item $stage -Recurse -Force
# only this version's two files, whatever else lies in the folder
$sums = foreach ($f in $setupOut, $zip) { "{0}  {1}" -f (Get-FileHash $f -Algorithm SHA256).Hash.ToLower(), (Split-Path $f -Leaf) }
$sums | Out-File (Join-Path $out "SHA256SUMS.txt") -Encoding ascii
"uwctl $version"
Get-ChildItem $out -File | ForEach-Object { "{0,-40} {1,12:N0} bytes" -f $_.Name, $_.Length }
