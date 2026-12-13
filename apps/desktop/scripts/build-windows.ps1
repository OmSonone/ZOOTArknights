param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

# Ensure Cargo / WinLibs tools are reachable in non-login shells.
$env:Path = [Environment]::GetEnvironmentVariable("Path", "User") + ";" + [Environment]::GetEnvironmentVariable("Path", "Machine")

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).Path
$DesktopDir = Join-Path $RepoRoot "apps\desktop"
$Manifest = Join-Path $DesktopDir "Cargo.toml"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $CargoText = Get-Content $Manifest -Raw
    if ($CargoText -match 'version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        $Version = "0.1.0"
    }
}
$Version = $Version.TrimStart('v')

Write-Host "Building ZOOT v$Version (release)..."
cargo build --manifest-path $Manifest --release -p zoot-gui
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$ReleaseExe = Join-Path $DesktopDir "target\release\zoot-gui.exe"
if (-not (Test-Path $ReleaseExe)) {
    throw "Expected release binary not found at $ReleaseExe"
}

$StageDir = Join-Path $DesktopDir "target\release-stage"
$OutputDir = Join-Path $RepoRoot "dist-release"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "data") | Out-Null
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

Copy-Item $ReleaseExe (Join-Path $StageDir "ZOOT.exe")
Copy-Item (Join-Path $RepoRoot "data\*.json") (Join-Path $StageDir "data")
Copy-Item (Join-Path $RepoRoot "NOTICE.md") (Join-Path $StageDir "NOTICE.md")

$PortableZip = Join-Path $OutputDir "ZOOT-Portable-$Version-x64.zip"
if (Test-Path $PortableZip) { Remove-Item -Force $PortableZip }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $PortableZip
Write-Host "Created $PortableZip"

$IsccCandidates = @(
    (Get-Command ISCC -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
    (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
    (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
    (Join-Path $env:LocalAppData "Programs\Inno Setup 6\ISCC.exe")
) | Where-Object { $_ -and (Test-Path $_) }

$Iscc = $IsccCandidates | Select-Object -First 1
if (-not $Iscc) {
    Write-Warning "Inno Setup (ISCC.exe) not found; skipping Setup .exe generation."
    exit 0
}

$IssPath = Join-Path $DesktopDir "packaging\windows\zoot.iss"
& $Iscc "/DMyAppVersion=$Version" "/DStageDir=$StageDir" "/DOutputDir=$OutputDir" $IssPath
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Release artifacts ready in $OutputDir"
Get-ChildItem $OutputDir | Select-Object Name, Length
