<#
.SYNOPSIS
  Nakroth Dev Mode Auto-Watcher (Incremental Build + Seamless Hot-Swap)
.DESCRIPTION
  Watches crates/ and Cargo.toml for edits, runs fast incremental `cargo build --bin nakroth`
  (or `-Release`), and stages `target\dev\nakroth-next.exe`.
  When Nakroth is running with Dev Mode enabled (`--dev` or Settings -> General -> Developer Mode),
  Nakroth automatically detects the new binary, persists your open tabs & AI chats, and hot-swaps
  into the updated build with zero manual restart!
#>
param(
    [switch]$Release,
    [switch]$Launch
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$Profile = if ($Release) { "release" } else { "debug" }
$TargetExe = Join-Path $RepoRoot "target\$Profile\nakroth.exe"
$DevDir = Join-Path $RepoRoot "target\dev"
$NextExe = Join-Path $DevDir "nakroth-next.exe"
New-Item -ItemType Directory -Force -Path $DevDir | Out-Null

function Invoke-DevBuild {
    $ts = Get-Date -Format "HH:mm:ss"
    Write-Host "[$ts] [NAKROTH DEV] Building ($Profile)..." -ForegroundColor Cyan
    if ($Release) {
        cargo build --release --bin nakroth
    } else {
        cargo build --bin nakroth
    }
    if ($LASTEXITCODE -eq 0 -and (Test-Path $TargetExe)) {
        Copy-Item -Force $TargetExe $NextExe
        $ts2 = Get-Date -Format "HH:mm:ss"
        Write-Host "[$ts2] [NAKROTH DEV] Staged target\dev\nakroth-next.exe -> Nakroth will hot-swap automatically!" -ForegroundColor Green
        return $true
    } else {
        Write-Host "[NAKROTH DEV] Build failed (waiting for next edit)..." -ForegroundColor Red
        return $false
    }
}

if ($Launch) {
    if (Invoke-DevBuild) {
        $env:NAKROTH_DEV = "1"
        $env:NAKROTH_DEV_SOURCE = $RepoRoot
        Start-Process -FilePath $NextExe -ArgumentList "--dev", "--new-window", $RepoRoot
    }
}

Write-Host "[NAKROTH DEV] Watching $RepoRoot\crates for Rust changes... (Ctrl+C to stop)" -ForegroundColor Yellow

$lastSnapshot = @{}
function Get-SourceSnapshot {
    $map = @{}
    Get-ChildItem -Path (Join-Path $RepoRoot "crates") -Recurse -File -Include *.rs,Cargo.toml | ForEach-Object {
        $map[$_.FullName] = $_.LastWriteTimeUtc.Ticks
    }
    $rootCargo = Join-Path $RepoRoot "Cargo.toml"
    if (Test-Path $rootCargo) {
        $map[$rootCargo] = (Get-Item $rootCargo).LastWriteTimeUtc.Ticks
    }
    return $map
}

$lastSnapshot = Get-SourceSnapshot

while ($true) {
    Start-Sleep -Milliseconds 700
    $now = Get-SourceSnapshot
    $changed = $false
    foreach ($k in $now.Keys) {
        if (-not $lastSnapshot.ContainsKey($k) -or $lastSnapshot[$k] -ne $now[$k]) {
            $changed = $true
            break
        }
    }
    if ($changed) {
        Start-Sleep -Milliseconds 350
        $lastSnapshot = Get-SourceSnapshot
        Invoke-DevBuild | Out-Null
    }
}
