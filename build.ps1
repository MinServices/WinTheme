# PowerShell 7 script to build and package WinTheme (.msi & .exe installers)
param(
    [switch]$SkipFrontendCheck
)

$ErrorActionPreference = "Stop"
$rootPath = $PSScriptRoot
$tauriDir = Join-Path $rootPath "src-tauri"
$installerOutDir = Join-Path $rootPath "Installer\bin"

Push-Location $rootPath
try {
    if (-not $SkipFrontendCheck) {
        Write-Host "`n[1/4] Typechecking Next.js frontend (npx tsc --noEmit)..." -ForegroundColor Cyan
        & npx tsc --noEmit
        if ($LASTEXITCODE -ne 0) {
            throw "Frontend TypeScript check failed!"
        }
    }

    Write-Host "`n[2/4] Building & staging native glass shell + hook binaries..." -ForegroundColor Cyan
    & pwsh -NoProfile -File (Join-Path $rootPath "build-native.ps1")
    if ($LASTEXITCODE -ne 0) {
        throw "Native hook & shell build failed!"
    }

    Write-Host "`n[3/4] Preparing Installer\bin output folder..." -ForegroundColor Cyan
    if (Test-Path $installerOutDir) {
        Remove-Item -Path (Join-Path $installerOutDir "*") -Recurse -Force
    } else {
        New-Item -ItemType Directory -Path $installerOutDir -Force | Out-Null
    }

    Write-Host "`n[4/4] Building WinTheme (.msi + .exe) via npm run tauri build..." -ForegroundColor Cyan
    & npm run tauri build
    if ($LASTEXITCODE -ne 0) {
        throw "Tauri bundle build failed!"
    }

    Push-Location $tauriDir
    try {
        $metaJson = & cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
        $cargoTargetDir = [string]$metaJson.target_directory
    }
    finally {
        Pop-Location
    }
    if (-not $cargoTargetDir) {
        $cargoTargetDir = Join-Path $tauriDir "target"
    }
    $bundleRoot = Join-Path $cargoTargetDir "release\bundle"
    $msiDir = Join-Path $bundleRoot "msi"
    $nsisDir = Join-Path $bundleRoot "nsis"

    $msiFiles = @()
    if (Test-Path $msiDir) {
        $msiFiles = @(Get-ChildItem -Path $msiDir -Filter "*.msi" -File | Sort-Object LastWriteTime -Descending)
    }
    $exeFiles = @()
    if (Test-Path $nsisDir) {
        $exeFiles = @(Get-ChildItem -Path $nsisDir -Filter "*-setup.exe" -File | Sort-Object LastWriteTime -Descending)
    }

    if ($msiFiles.Count -eq 0 -or $exeFiles.Count -eq 0) {
        throw "Expected both .msi and .exe installers under '$bundleRoot' (msi=$($msiFiles.Count), nsis=$($exeFiles.Count))."
    }

    $primaryMsi = $msiFiles[0]
    $primaryExe = $exeFiles[0]

    $destVersionedMsi = Join-Path $installerOutDir $primaryMsi.Name
    $destStableMsi = Join-Path $installerOutDir "WinThemeSetup.msi"
    Copy-Item $primaryMsi.FullName $destVersionedMsi -Force
    Copy-Item $primaryMsi.FullName $destStableMsi -Force

    $destVersionedExe = Join-Path $installerOutDir $primaryExe.Name
    $destStableExe = Join-Path $installerOutDir "WinThemeSetup.exe"
    Copy-Item $primaryExe.FullName $destVersionedExe -Force
    Copy-Item $primaryExe.FullName $destStableExe -Force

    Write-Host "`n=======================================================" -ForegroundColor Green
    Write-Host "BUILD SUCCESSFUL!" -ForegroundColor Green
    Write-Host "Installer MSI : $destStableMsi ($($primaryMsi.Name))" -ForegroundColor Yellow
    Write-Host "Installer EXE : $destStableExe ($($primaryExe.Name))" -ForegroundColor Yellow
    Write-Host "=======================================================" -ForegroundColor Green
}
finally {
    Pop-Location
}
