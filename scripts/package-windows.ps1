[CmdletBinding()]
param(
    [string]$Version = "",
    [switch]$SkipBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $RepoRoot

$cargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw "Failed to read version from Cargo.toml"
}
$CargoVersion = $Matches[1]

if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = $CargoVersion
}
$Version = $Version.TrimStart("v")
if ($Version -ne $CargoVersion) {
    throw "Version $Version does not match Cargo.toml $CargoVersion. Bump workspace.package.version before tagging."
}

Write-Host "==> Packaging Moka v$Version (Windows x64)" -ForegroundColor Cyan

if (-not $SkipBuild) {
    Write-Host "==> Building release binary..." -ForegroundColor Cyan
    cargo build --release -p moka
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
}

$Exe = Join-Path $RepoRoot "target\release\moka.exe"
if (-not (Test-Path $Exe)) {
    throw "Missing binary: $Exe"
}

$DistDir = Join-Path $RepoRoot "dist"
$StageDir = Join-Path $DistDir "stage"
if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
Copy-Item $Exe (Join-Path $StageDir "moka.exe")

$ZipName = "moka-v$Version-windows-x64-portable.zip"
$ZipPath = Join-Path $DistDir $ZipName
if (Test-Path $ZipPath) {
    Remove-Item -Force $ZipPath
}
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal
Write-Host "==> Created portable archive: $ZipPath" -ForegroundColor Green

$IsccCandidates = @(
    @(
        (Get-Command "ISCC.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles}\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) -and (Test-Path $_) }
)

$SetupBaseName = "moka-v$Version-windows-x64-setup"
$SetupPath = Join-Path $DistDir "$SetupBaseName.exe"
if (Test-Path $SetupPath) {
    Remove-Item -Force $SetupPath
}

if ($IsccCandidates.Count -gt 0) {
    $Iscc = $IsccCandidates[0]
    $IssFile = Join-Path $RepoRoot "packaging\windows\installer.iss"
    Write-Host "==> Building Inno Setup installer via $Iscc..." -ForegroundColor Cyan
    & $Iscc `
        "/DAppVersion=$Version" `
        "/DSourceDir=$StageDir" `
        "/DOutputDir=$DistDir" `
        "/DOutputBaseName=$SetupBaseName" `
        $IssFile
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }
    Write-Host "==> Created installer: $SetupPath" -ForegroundColor Green
} elseif ($env:MOKA_REQUIRE_INSTALLER -eq "1") {
    throw "Inno Setup (ISCC.exe) not found, but MOKA_REQUIRE_INSTALLER=1"
} else {
    Write-Host "==> Inno Setup (ISCC.exe) not found; skipping installer (portable zip is ready)." -ForegroundColor Yellow
}

$Artifacts = @($ZipPath)
if (Test-Path $SetupPath) {
    $Artifacts += $SetupPath
}
$SumsPath = Join-Path $DistDir "SHA256SUMS.txt"
$Lines = foreach ($file in $Artifacts) {
    $hash = (Get-FileHash -Path $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $name = Split-Path -Leaf $file
    "$hash  $name"
}
$Lines | Set-Content -Path $SumsPath -Encoding ascii
Write-Host "==> Wrote checksums: $SumsPath" -ForegroundColor Green
Get-Content $SumsPath
