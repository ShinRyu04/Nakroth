$ErrorActionPreference = "Stop"
$Root = Resolve-Path "$PSScriptRoot\..\.."
$BinDir = Join-Path $Root "dist\Nakroth-Windows-x64\bin"
$ExePath = Join-Path $Root "dist\Nakroth-Windows-x64\nakroth.exe"

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$BinDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$BinDir", "User")
    Write-Host "[Nakroth] Added $BinDir to User PATH" -ForegroundColor Green
}

# Register Explorer Context Menu ("Open with Nakroth")
$RegBase = "HKCU:\Software\Classes\Directory\Background\shell\Nakroth"
New-Item -Path "$RegBase\command" -Force | Out-Null
Set-ItemProperty -Path $RegBase -Name "(Default)" -Value "Open with Nakroth"
Set-ItemProperty -Path $RegBase -Name "Icon" -Value "$ExePath,0"
Set-ItemProperty -Path "$RegBase\command" -Name "(Default)" -Value "`"$ExePath`" `"%V`""
Write-Host "[Nakroth] Registered Windows Explorer 'Open with Nakroth' context menu." -ForegroundColor Green
