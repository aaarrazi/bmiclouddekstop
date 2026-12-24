<#
.SYNOPSIS
    Downloads rclone.exe (Windows amd64) and winfsp.msi for bundling into BMI Cloud Dekstop.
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

$winfspMsi = Join-Path $resourcesDir "winfsp.msi"
if (-not (Test-Path $winfspMsi)) {
    Write-Host "Fetching latest official WinFsp MSI release from GitHub..."
    $headers = @{ "User-Agent" = "BMICloudDekstop-Build" }
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/winfsp/winfsp/releases/latest" -Headers $headers
    $msiAsset = $release.assets | Where-Object { $_.name -match '^winfsp-.*\.msi$' } | Select-Object -First 1
    if (-not $msiAsset) {
        throw "Could not find WinFsp .msi asset in latest GitHub release."
    }
    Write-Host "Downloading $($msiAsset.name)..."
    Invoke-WebRequest -Uri $msiAsset.browser_download_url -OutFile $winfspMsi -Headers $headers
    Write-Host "Saved WinFsp installer to $winfspMsi"
} else {
    Write-Host "winfsp.msi already present at $winfspMsi"
}
