param(
    [switch]$SkipBuild,
    [string]$Version = "1.1.15"
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path "$PSScriptRoot\.."
$Dist = Join-Path $Root "dist\Nakroth-Windows-x64"
$BinDir = Join-Path $Dist "bin"

if (-not $SkipBuild) {
    Write-Host "[Nakroth] Building Windows x64 release binaries..." -ForegroundColor Red
    Push-Location $Root
    cargo build --release -j 2 -p nakroth -p cli_shim -p host
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    Pop-Location
}

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
Copy-Item (Join-Path $Root "target\release\nakroth.exe") $Dist -Force
Copy-Item (Join-Path $Root "target\release\nakroth-cli.exe") $BinDir -Force
Copy-Item (Join-Path $Root "target\release\nakroth-remote-server.exe") $BinDir -Force
Copy-Item (Join-Path $Root "scripts\windows\nk.cmd") (Join-Path $BinDir "nk.cmd") -Force
Copy-Item (Join-Path $Root "scripts\windows\nk.cmd") (Join-Path $BinDir "nakroth.cmd") -Force

Copy-Item (Join-Path $Root 'LICENSE') $Dist -Force
Copy-Item (Join-Path $Root 'third-party') $Dist -Recurse -Force
# Extension-host build artifacts are not runtime payload; keep the installer small.
Remove-Item (Join-Path $Dist 'third-party\rscode\native\target') -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $Dist 'third-party\rscode\native\.cargo') -Recurse -Force -ErrorAction SilentlyContinue

# Optional Authenticode Code Signing when NAKROTH_WIN_CERT_PFX is configured
$SignTool = Get-Command signtool.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if ($env:NAKROTH_WIN_CERT_PFX -and (Test-Path $env:NAKROTH_WIN_CERT_PFX) -and $SignTool) {
    Write-Host "[Nakroth] Signing Windows binaries with Authenticode certificate..." -ForegroundColor Green
    $SignTargets = @((Join-Path $Dist "nakroth.exe"), (Join-Path $BinDir "nakroth-cli.exe"), (Join-Path $BinDir "nakroth-remote-server.exe"))
    foreach ($bin in $SignTargets) {
        & $SignTool sign /fd SHA256 /f $env:NAKROTH_WIN_CERT_PFX /p $env:NAKROTH_WIN_CERT_PASS /tr http://timestamp.digicert.com /td SHA256 $bin
        if ($LASTEXITCODE -ne 0) { throw "signtool failed on $bin" }
    }
}

$ZipPath = Join-Path $Root "dist\Nakroth-Windows-x64-Portable.zip"
if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
Compress-Archive -Path "$Dist\*" -DestinationPath $ZipPath
Write-Host "[Nakroth] Portable bundle created at $ZipPath" -ForegroundColor Green

# Build Inno Setup .exe installer if ISCC.exe is installed
$IsccCandidates = @(
    (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) }

$Iscc = $IsccCandidates | Select-Object -First 1
if ($Iscc) {
    $IssPath = Join-Path $Root "scripts\windows\nakroth.iss"
    Write-Host "[Nakroth] Compiling Windows installer with $Iscc..." -ForegroundColor Red
    & $Iscc "/DMyAppVersion=$Version" $IssPath
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }
    $SetupExe = Join-Path $Root "dist\Nakroth-Setup-$Version-x64.exe"
    if ($env:NAKROTH_WIN_CERT_PFX -and (Test-Path $env:NAKROTH_WIN_CERT_PFX) -and $SignTool) {
        & $SignTool sign /fd SHA256 /f $env:NAKROTH_WIN_CERT_PFX /p $env:NAKROTH_WIN_CERT_PASS /tr http://timestamp.digicert.com /td SHA256 $SetupExe
        if ($LASTEXITCODE -ne 0) { throw "signtool failed on $SetupExe" }
    }
    Write-Host "[Nakroth] Windows Installer created at $SetupExe" -ForegroundColor Green
} else {
    Write-Warning "[Nakroth] Inno Setup 6 (ISCC.exe) not found. Install via: winget install JRSoftware.InnoSetup"
}

# Write SHA256SUMS.txt for all distributable artifacts
$Artifacts = Get-ChildItem (Join-Path $Root "dist") -File | Where-Object { $_.Extension -in @('.exe', '.zip', '.deb', '.rpm', '.AppImage', '.dmg', '.pkg') }
if ($Artifacts) {
    $Lines = foreach ($f in $Artifacts) {
        $h = (Get-FileHash -Algorithm SHA256 -Path $f.FullName).Hash.ToLowerInvariant()
        "$h  $($f.Name)"
    }
    $SumPath = Join-Path $Root "dist\SHA256SUMS.txt"
    $Lines -join "`n" | Set-Content -Path $SumPath -Encoding ASCII
    Write-Host "[Nakroth] Checksums written to $SumPath" -ForegroundColor Green
}

# Automatically mirror release artifacts into dist\release-v<Version>\ for clean per-version staging
$StageDir = Join-Path $Root "dist\release-v$Version"
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
$SetupPath = Join-Path $Root "dist\Nakroth-Setup-$Version-x64.exe"
if (Test-Path $SetupPath) { Copy-Item $SetupPath $StageDir -Force }
if (Test-Path $ZipPath) { Copy-Item $ZipPath $StageDir -Force }
Copy-Item (Join-Path $Root "scripts\install.ps1") $StageDir -Force
Copy-Item (Join-Path $Root "scripts\install.sh") $StageDir -Force
Write-Host "[Nakroth] Mirrored Windows release artifacts into $StageDir" -ForegroundColor Green
