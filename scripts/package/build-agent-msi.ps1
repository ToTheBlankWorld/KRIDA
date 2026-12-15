#requires -Version 5.1
<#
.SYNOPSIS
    Builds the KRIDA agent MSI with the WiX 3.14 toolset.

.DESCRIPTION
    Compiles deploy/windows/agent/KridaAgent.wxs against the release agent
    binary and the seed configuration, links KridaAgent-<Version>-x64.msi and
    writes a SHA-256 sidecar file.

    WiX is not vendored in this repository. Install WiX Toolset 3.14.1
    binaries (wix314-binaries.zip from the wixtoolset/wix3 release) somewhere
    and pass -WixBin or set WIX_BIN to the directory containing candle.exe
    and light.exe.

.PARAMETER WixBin
    Directory containing candle.exe, light.exe, WixUtilExtension.dll and
    WixUtilExtension.xsd. Defaults to $env:WIX_BIN.

.PARAMETER AgentExe
    Path to the release krida-agent.exe. Defaults to target/release.

.PARAMETER ConfigFile
    Seed configuration installed only when ProgramData\KRIDA\agent.toml does
    not already exist. Defaults to the repository's agent.toml.example.

.PARAMETER Version
    Product version. Must be numeric (major.minor.build).

.PARAMETER OutputDir
    Directory for the built MSI and its SHA-256 file. Defaults to
    target/package.

.EXAMPLE
    $env:WIX_BIN = 'C:\Tools\wix314'
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package\build-agent-msi.ps1
#>
[CmdletBinding()]
param(
    [string]$WixBin = $env:WIX_BIN,
    [string]$AgentExe,
    [string]$ConfigFile,
    [string]$Version = '1.0.0',
    [string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

if (-not $WixBin) {
    throw 'Set -WixBin or $env:WIX_BIN to the WiX 3.14 binaries directory (candle.exe, light.exe)'
}
$WixBin = (Resolve-Path $WixBin).Path
$candle = Join-Path $WixBin 'candle.exe'
$light = Join-Path $WixBin 'light.exe'
$utilDll = Join-Path $WixBin 'WixUtilExtension.dll'
foreach ($required in @($candle, $light, $utilDll)) {
    if (-not (Test-Path -LiteralPath $required)) {
        throw "WiX component not found: $required"
    }
}

if (-not $AgentExe) { $AgentExe = Join-Path $repo 'target\release\krida-agent.exe' }
if (-not $ConfigFile) { $ConfigFile = Join-Path $repo 'crates\krida-agent\agent.toml.example' }
if (-not $OutputDir) { $OutputDir = Join-Path $repo 'target\package' }

if (-not (Test-Path -LiteralPath $AgentExe)) {
    throw "Agent binary not found: $AgentExe. Run: cargo build --release -p krida-agent --bin krida-agent"
}
if (-not (Test-Path -LiteralPath $ConfigFile)) {
    throw "Seed configuration not found: $ConfigFile"
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be major.minor.build, got '$Version'"
}

$AgentExe = (Resolve-Path $AgentExe).Path
$ConfigFile = (Resolve-Path $ConfigFile).Path
if (-not (Test-Path -LiteralPath $OutputDir)) {
    New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
}
$OutputDir = (Resolve-Path $OutputDir).Path

$work = Join-Path ([System.IO.Path]::GetTempPath()) ('krida-msi-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $work | Out-Null
try {
    $wxs = Join-Path $repo 'deploy\windows\agent\KridaAgent.wxs'
    $wixobj = Join-Path $work 'KridaAgent.wixobj'
    $msiName = "KridaAgent-$Version-x64.msi"
    $msiPath = Join-Path $OutputDir $msiName

    # WiX 3 is a .NET Framework toolset; invoke it as a child process and check
    # the exit code instead of trusting a pipeline that can hide failures.
    & $candle -nologo -arch x64 `
        -dVersion="$Version" `
        -dAgentExe="$AgentExe" `
        -dConfigFile="$ConfigFile" `
        -ext WixUtilExtension `
        -out "$wixobj" "$wxs"
    if ($LASTEXITCODE -ne 0) { throw "candle failed with exit code $LASTEXITCODE" }

    & $light -nologo -sval `
        -ext WixUtilExtension `
        -out "$msiPath" "$wixobj"
    if ($LASTEXITCODE -ne 0) { throw "light failed with exit code $LASTEXITCODE" }

    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $msiPath).Hash.ToLowerInvariant()
    $sidecar = "$msiPath.sha256"
    Set-Content -LiteralPath $sidecar -Value "$hash  $msiName" -Encoding Ascii

    Write-Output "built  : $msiPath"
    Write-Output "sha256 : $hash"
    Write-Output "sidecar: $sidecar"
    Write-Output ("bytes  : {0}" -f (Get-Item -LiteralPath $msiPath).Length)
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
