$ErrorActionPreference = "Stop"
$ManifestUrl = "https://github.com/ShinRyu04/Nakroth/releases/latest/download/latest.json"
$TrustedPrefix = "https://github.com/ShinRyu04/Nakroth/releases/download/"

Write-Host "[Nakroth] Fetching latest release manifest..." -ForegroundColor Red
$m = Invoke-RestMethod -Uri $ManifestUrl -Headers @{ "User-Agent" = "Nakroth-Installer" }
$asset = $m.platforms.windows_exe
if (-not $asset -or -not $asset.url -or -not $asset.filename) {
    throw "[Nakroth] Release manifest is missing windows_exe asset metadata."
}
if (-not $asset.url.StartsWith($TrustedPrefix) -or $asset.url.Contains("..")) {
    throw "[Nakroth] Refusing untrusted installer URL: $($asset.url)"
}
if (-not $asset.sha256 -or ($asset.sha256.Trim() -notmatch '^[0-9a-fA-F]{64}$')) {
    throw "[Nakroth] Release manifest is missing a valid SHA-256 checksum for $($asset.filename)."
}

$safeName = [System.IO.Path]::GetFileName($asset.filename)
$tmp = Join-Path $env:TEMP $safeName
Write-Host "[Nakroth] Downloading $safeName (v$($m.version), $($asset.size_mb) MB)..." -ForegroundColor Red
Invoke-WebRequest -Uri $asset.url -OutFile $tmp -UseBasicParsing
$hash = (Get-FileHash -Algorithm SHA256 -Path $tmp).Hash.ToLowerInvariant()
if ($hash -ne $asset.sha256.Trim().ToLowerInvariant()) {
    Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    throw "[Nakroth] SHA-256 verification failed! Expected $($asset.sha256), got $hash"
}
Write-Host "[Nakroth] SHA-256 verified. Launching installer..." -ForegroundColor Green
Start-Process -FilePath $tmp -Wait
Remove-Item $tmp -Force -ErrorAction SilentlyContinue
Write-Host "[Nakroth] Installation complete. Launch 'nakroth' or 'nk' from any terminal." -ForegroundColor Green
