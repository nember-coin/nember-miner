# Builds the launcher's release zip from the official miner release zip, so the miner
# inside is byte for byte the one on the release page (nothing is rebuilt here).
#   ./build.sh windows ; ./build.sh licenses      (first, in gui/)
#   powershell -File package\make-package.ps1 -MinerZip <official nember-miner-...-windows-x64-cuda12.8.zip>
# Output in gui\dist\: nember-miner-gui-<version>-windows-x64.zip and its .sha256sum.
param(
    [Parameter(Mandatory = $true)][string]$MinerZip,
    [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"
$gui = Split-Path $PSScriptRoot -Parent
if (-not $OutDir) { $OutDir = Join-Path $gui "dist" }
$version = (Select-String -Path (Join-Path $gui "Cargo.toml") -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$name = "nember-miner-gui-$version-windows-x64"
$exe = Join-Path $OutDir "Nember Miner GUI.exe"
$licenses = Join-Path $OutDir "THIRD-PARTY-LICENSES.txt"
foreach ($f in $MinerZip, $exe, $licenses) { if (-not (Test-Path $f)) { throw "missing: $f" } }

$work = Join-Path $OutDir "package-work"
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory $work | Out-Null
Expand-Archive -Path $MinerZip -DestinationPath $work
$inner = @(Get-ChildItem $work -Directory)
if ($inner.Count -ne 1) { throw "expected one folder in the miner zip" }
$dir = Join-Path $work $name
Rename-Item $inner[0].FullName $name
# The miner zip must hold exactly what the classic package holds.
$want = "LICENSE", "LICENSE-ethash.txt", "nember-miner.exe", "start-mining.bat"
foreach ($f in $want) { if (-not (Test-Path (Join-Path $dir $f))) { throw "not in the miner zip: $f" } }
if (-not (Get-ChildItem $dir -Filter "nvrtc64_*.dll")) { throw "no nvrtc DLL in the miner zip" }

Copy-Item $exe $dir
Copy-Item (Join-Path $gui "package\README.txt") $dir
Copy-Item $licenses $dir
Get-ChildItem $dir | Format-Table Name, Length -AutoSize | Out-String | Write-Host

$zip = Join-Path $OutDir "$name.zip"
if (Test-Path $zip) { Remove-Item $zip }
# Windows tar (bsdtar) writes "/" in the zip paths; Compress-Archive in PowerShell 5.1
# writes "\", which unzip on Linux and macOS turns into odd file names.
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $work $name
if ($LASTEXITCODE -ne 0) { throw "tar failed: $LASTEXITCODE" }
Remove-Item -Recurse -Force $work
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
# LF line ending, so `sha256sum -c` also works on Linux.
[IO.File]::WriteAllText("$zip.sha256sum", "$hash  $name.zip`n")
Write-Host "$hash  $name.zip"
