<#
.SYNOPSIS
    Reproducible Windows packaging script for OmnesAgent Desktop ADE + Rust Gateway.
    Produces Inno Setup installer (OmnesAgent-Setup-v<ver>-x64.exe), portable ZIP (R6),
    and SHA256SUMS.txt.
#>
[CmdletBinding()]
param(
    [switch]$SkipBackend,
    [switch]$SkipFrontend,
    [switch]$SkipInstaller,
    [switch]$Sign,
    [string]$OutDir = "dist"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$BackendCargo = Join-Path $RepoRoot "backend\Cargo.toml"
if (-not (Test-Path $BackendCargo)) {
    throw "backend/Cargo.toml not found at $BackendCargo"
}

# Parse [workspace.package] version
$CargoText = Get-Content -Path $BackendCargo -Raw -Encoding UTF8
$VersionMatch = [regex]::Match($CargoText, '\[workspace\.package\][\s\S]*?version\s*=\s*"([^"]+)"')
if (-not $VersionMatch.Success) {
    throw "Unable to parse [workspace.package] version from $BackendCargo"
}
$Version = $VersionMatch.Groups[1].Value
Write-Host "[package_windows] OmnesAgent version: v$Version"

if (-not $SkipBackend) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo not found on PATH"
    }
    Write-Host "[package_windows] Building Rust gateway (release)..."
    Push-Location (Join-Path $RepoRoot "backend")
    try {
        cargo build --release --offline -p omnesagent
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

if (-not $SkipFrontend) {
    if (-not (Get-Command flutter -ErrorAction SilentlyContinue)) {
        throw "flutter not found on PATH"
    }
    Write-Host "[package_windows] Building Flutter Desktop Windows (release)..."
    Push-Location (Join-Path $RepoRoot "frontend\desktop")
    try {
        flutter build windows --release
        if ($LASTEXITCODE -ne 0) { throw "flutter build windows failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$OutPath = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $RepoRoot $OutDir }
$StagingDir = Join-Path $OutPath "staging-v$Version"
if (Test-Path $StagingDir) {
    Remove-Item -Path $StagingDir -Recurse -Force
}
New-Item -ItemType Directory -Path (Join-Path $StagingDir "bin") -Force | Out-Null

$FlutterReleaseDir = Join-Path $RepoRoot "frontend\desktop\build\windows\x64\runner\Release"
$GatewayExe = Join-Path $RepoRoot "backend\target\release\omnesagent.exe"

if (-not (Test-Path $FlutterReleaseDir)) {
    throw "Flutter release directory not found: $FlutterReleaseDir"
}
if (-not (Test-Path $GatewayExe)) {
    throw "Gateway release binary not found: $GatewayExe"
}

Write-Host "[package_windows] Populating staging directory: $StagingDir"
Get-ChildItem -Path $FlutterReleaseDir | Where-Object { $_.Name -ne "omnesagent-backend.exe" } | ForEach-Object {
    Copy-Item -Path $_.FullName -Destination $StagingDir -Recurse -Force
}
Copy-Item -Path $GatewayExe -Destination (Join-Path $StagingDir "bin\omnesagent.exe") -Force

$ReadmeTxt = @"
OmnesAgent v$Version (Windows x64)
- Local Gateway listens on 127.0.0.1:42617
- User data and sessions live in %USERPROFILE%\.omnesagent (preserved on uninstall)
"@
Set-Content -Path (Join-Path $StagingDir "README.txt") -Value $ReadmeTxt -Encoding UTF8

# R6 (from rokartur/rscode): Portable ZIP archive alongside Inno Setup installer
$PortableZip = Join-Path $OutPath "OmnesAgent-portable-v$Version-win-x64.zip"
if (Test-Path $PortableZip) { Remove-Item -Path $PortableZip -Force }
Write-Host "[package_windows] Creating portable archive: $PortableZip"
Compress-Archive -Path (Join-Path $StagingDir "*") -DestinationPath $PortableZip -CompressionLevel Optimal

$Artifacts = New-Object System.Collections.Generic.List[string]
$Artifacts.Add($PortableZip)

if (-not $SkipInstaller) {
    $IsccCandidates = @(
        (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        "C:\Program Files\Inno Setup 6\ISCC.exe"
    ) | Where-Object { $_ -and (Test-Path $_) }

    $IsccPath = $IsccCandidates | Select-Object -First 1
    if ($IsccPath) {
        $IssFile = Join-Path $PSScriptRoot "omnesagent.iss"
        Write-Host "[package_windows] Compiling Inno Setup installer via $IsccPath..."
        & $IsccPath "/DAppVersion=$Version" "/DStagingDir=$StagingDir" "/DOutputDir=$OutPath" $IssFile
        if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

        $SetupExe = Join-Path $OutPath "OmnesAgent-Setup-v$Version-x64.exe"
        if ($Sign -and (Get-Command signtool -ErrorAction SilentlyContinue) -and $env:SIGN_PFX_PATH -and $env:SIGN_PFX_PASSWORD) {
            signtool sign /f $env:SIGN_PFX_PATH /p $env:SIGN_PFX_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $SetupExe
        }
        if (Test-Path $SetupExe) {
            $Artifacts.Add($SetupExe)
        }
    } else {
        Write-Warning "ISCC.exe (Inno Setup 6) not found; skipped .exe installer compilation. Portable ZIP is ready."
    }
}

# R6: Generate SHA256SUMS.txt
$SumsPath = Join-Path $OutPath "SHA256SUMS.txt"
$SumLines = foreach ($artifact in $Artifacts) {
    $hash = (Get-FileHash -Path $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $artifact)"
}
Set-Content -Path $SumsPath -Value $SumLines -Encoding ASCII
Write-Host "[package_windows] Done. Checksums written to $SumsPath"
$SumLines | ForEach-Object { Write-Host "  $_" }
