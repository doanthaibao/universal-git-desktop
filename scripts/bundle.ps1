# Builds the Windows release in target/bundle/: the installer a person
# downloads, and the zip the app downloads to update itself — it holds
# just the program, which is all an install is.
#
#   powershell -ExecutionPolicy Bypass -File scripts\bundle.ps1
#
# Needs Inno Setup 6 (winget install JRSoftware.InnoSetup).
$ErrorActionPreference = "Stop"

Set-Location "$PSScriptRoot\.."
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
$out = "target\bundle"

cargo build --release -p mergeline-app
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null

# The update download: mergeline.exe at the zip's top, where the app's own
# update code looks for it.
Compress-Archive -Path "target\release\mergeline.exe" `
    -DestinationPath "$out\Universal-Git-Desktop-$version-windows.zip" -Force

$iscc = Get-Command iscc -ErrorAction SilentlyContinue
if (-not $iscc) {
    $iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw "Inno Setup 6 is not installed (winget install JRSoftware.InnoSetup)." }
& $iscc /DMyAppVersion=$version scripts\setup.iss | Out-Host
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Get-ChildItem $out
