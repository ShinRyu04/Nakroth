$ErrorActionPreference = "Stop"
$ManifestUrl = "https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json"
Write-Host "[Nakroth] Fetching latest release manifest..." -ForegroundColor Red
$m = Invoke-RestMethod -Uri $ManifestUrl -Headers @{ "User-Agent" = "Nakroth-Installer" }
$asset = $m.platforms.windows_exe
$tmp = Join-Path $env:TEMP $asset.filename
Write-Host "[Nakroth] Downloading $($asset.filename) (v$($m.version), $($asset.size_mb) MB)..." -ForegroundColor Red
Invoke-WebRequest -Uri $asset.url -OutFile $tmp -UseBasicParsing
$hash = (Get-FileHash -Algorithm SHA256 -Path $tmp).Hash.ToLowerInvariant()
if ($asset.sha256 -and ($hash -ne $asset.sha256.ToLowerInvariant())) {
    Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    throw "[Nakroth] SHA-256 verification failed! Expected $($asset.sha256), got $hash"
}
Write-Host "[Nakroth] SHA-256 verified. Launching installer..." -ForegroundColor Green
Start-Process -FilePath $tmp -Wait
Remove-Item $tmp -Force -ErrorAction SilentlyContinue
Write-Host "[Nakroth] Installation complete. Launch 'nakroth' or 'nk' from any terminal." -ForegroundColor Green
