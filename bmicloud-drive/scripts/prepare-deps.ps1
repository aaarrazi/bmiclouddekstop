<#
.SYNOPSIS
    Downloads rclone.exe (Windows amd64) and checks WinFsp installation for BMI Cloud Drive.
#>
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$rootDir = Split-Path -Parent $scriptDir
$resourcesDir = Join-Path $rootDir "src-tauri\resources"
New-Item -ItemType Directory -Force -Path $resourcesDir | Out-Null

$rcloneExe = Join-Path $resourcesDir "rclone.exe"
if (-not (Test-Path $rcloneExe)) {
    Write-Host "Downloading official rclone (Windows amd64)..."
    $zipPath = Join-Path $env:TEMP "rclone-current-windows-amd64.zip"
    $extractDir = Join-Path $env:TEMP "rclone-extract"
    if (Test-Path $extractDir) { Remove-Item -Recurse -Force $extractDir }

    Invoke-WebRequest -Uri "https://downloads.rclone.org/rclone-current-windows-amd64.zip" -OutFile $zipPath
    Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force

    $found = Get-ChildItem -Path $extractDir -Filter "rclone.exe" -Recurse | Select-Object -First 1
    if (-not $found) {
        throw "rclone.exe not found inside downloaded archive."
    }
    Copy-Item -Path $found.FullName -Destination $rcloneExe -Force
    Remove-Item -Force $zipPath
    Remove-Item -Recurse -Force $extractDir
    Write-Host "Saved rclone.exe to $rcloneExe"
} else {
    Write-Host "rclone.exe already present at $rcloneExe"
}

$winfspDll = "C:\Program Files (x86)\WinFsp\bin\winfsp-x64.dll"
if (Test-Path $winfspDll) {
    Write-Host "WinFsp is installed."
} else {
    Write-Warning "WinFsp is not installed yet. Install it via: winget install WinFsp.WinFsp"
}
