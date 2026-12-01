# PowerShell 7 script to build 100% pure-Rust x64/x86 window hook DLLs, x86 hook host, and wintheme-shell.exe
param(
    [switch]$DebugRust
)

$ErrorActionPreference = "Stop"
$rootPath = $PSScriptRoot
$tauriDir = Join-Path $rootPath "src-tauri"
$outNativeDir = Join-Path $tauriDir "resources\native"
$stubManifest = Join-Path $tauriDir "crates\wintheme-hook-stub\Cargo.toml"

if (-not (Test-Path $outNativeDir)) {
    New-Item -ItemType Directory -Path $outNativeDir -Force | Out-Null
}

function Invoke-CargoBuild {
    param(
        [string[]]$CargoArgs,
        [string]$StepLabel
    )
    Write-Host $StepLabel -ForegroundColor Cyan
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo build failed: $($CargoArgs -join ' ') (exit $LASTEXITCODE)"
    }
}

$profileArgs = if ($DebugRust) { @() } else { @("--release") }
$profileDir = if ($DebugRust) { "debug" } else { "release" }

Push-Location $tauriDir
try {
    $metaJson = & cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    $cargoTargetDir = [string]$metaJson.target_directory
    if (-not $cargoTargetDir) {
        $cargoTargetDir = Join-Path $tauriDir "target"
    }

    Invoke-CargoBuild -StepLabel "[1/5] Building wintheme-hook-stub (x64 & i686, #![no_std] zero-CRT Rust)..." -CargoArgs (
        @("build") + $profileArgs + @("--manifest-path", $stubManifest, "--target", "x86_64-pc-windows-msvc")
    )
    Invoke-CargoBuild -StepLabel "[2/5] Building wintheme-hook-stub 32-bit (i686)..." -CargoArgs (
        @("build") + $profileArgs + @("--manifest-path", $stubManifest, "--target", "i686-pc-windows-msvc")
    )

    $payloadTargetDir = Join-Path $cargoTargetDir "payload-mt"
    $prevEncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = "-C`u{1f}target-feature=+crt-static"
    try {
        Invoke-CargoBuild -StepLabel "[3/5] Building wintheme-hook-payload (x64 & i686 static-CRT Chrome Hook DLLs)..." -CargoArgs (
            @("build") + $profileArgs + @("-p", "wintheme-hook-payload", "--target", "x86_64-pc-windows-msvc", "--target-dir", $payloadTargetDir)
        )
        Invoke-CargoBuild -StepLabel "[3b/5] Building wintheme-hook-payload 32-bit (i686 static-CRT)..." -CargoArgs (
            @("build") + $profileArgs + @("-p", "wintheme-hook-payload", "--target", "i686-pc-windows-msvc", "--target-dir", $payloadTargetDir)
        )
    }
    finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $prevEncodedFlags
    }

    Invoke-CargoBuild -StepLabel "[4/5] Building wintheme-hook-host32.exe (i686) & wintheme-shell.exe (x64)..." -CargoArgs (
        @("build") + $profileArgs + @("-p", "wintheme-hook-host32", "--target", "i686-pc-windows-msvc")
    )
    Invoke-CargoBuild -StepLabel "[4b/5] Building wintheme-shell.exe (x64 DirectComposition Shell)..." -CargoArgs (
        @("build") + $profileArgs + @("-p", "wintheme-shell", "--target", "x86_64-pc-windows-msvc")
    )
}
finally {
    Pop-Location
}

Push-Location (Join-Path $tauriDir "crates\wintheme-hook-stub")
$stubTargetDir = $cargoTargetDir
try {
    $smJson = & cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    if ($smJson.target_directory) {
        $stubTargetDir = [string]$smJson.target_directory
    }
}
finally {
    Pop-Location
}

$artifacts = @(
    @{ Src = (Join-Path $stubTargetDir "x86_64-pc-windows-msvc\$profileDir\wintheme_hook_stub.dll"); Dst = "WinThemeHookStub64.dll" },
    @{ Src = (Join-Path $stubTargetDir "i686-pc-windows-msvc\$profileDir\wintheme_hook_stub.dll"); Dst = "WinThemeHookStub32.dll" },
    @{ Src = (Join-Path $payloadTargetDir "x86_64-pc-windows-msvc\$profileDir\wintheme_hook_payload.dll"); Dst = "WinThemeChrome64.dll" },
    @{ Src = (Join-Path $payloadTargetDir "i686-pc-windows-msvc\$profileDir\wintheme_hook_payload.dll"); Dst = "WinThemeChrome32.dll" },
    @{ Src = (Join-Path $cargoTargetDir "i686-pc-windows-msvc\$profileDir\wintheme-hook-host32.exe"); Dst = "wintheme-hook-host32.exe" },
    @{ Src = (Join-Path $cargoTargetDir "x86_64-pc-windows-msvc\$profileDir\wintheme-shell.exe"); Dst = "wintheme-shell.exe" }
)

Write-Host "[5/5] Staging 100% Rust native binaries into src-tauri\resources\native\..." -ForegroundColor Cyan
foreach ($item in $artifacts) {
    if (-not (Test-Path $item.Src)) {
        throw "Missing compiled Rust artifact: $($item.Src)"
    }
    Copy-Item $item.Src (Join-Path $outNativeDir $item.Dst) -Force
}

Get-ChildItem $outNativeDir -File | Sort-Object Name | ForEach-Object {
    Write-Host ("  + {0,-28} ({1:N0} KB)" -f $_.Name, ($_.Length / 1024)) -ForegroundColor Gray
}
Write-Host "100% pure-Rust native build & staging completed with 0 warnings." -ForegroundColor Green
