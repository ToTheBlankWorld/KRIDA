#requires -Version 5.1
<#
.SYNOPSIS
    Builds a deterministic KRIDA release bundle with SHA-256 checksums.

.DESCRIPTION
    Packages the already-built release binaries, the built dashboard, the
    deployment and packaging scripts, the agent configuration template and the
    product documentation into:

      <OutputRoot>\krida-v<Version>-windows-x64\
      <OutputRoot>\krida-v<Version>-windows-x64.zip
      <OutputRoot>\krida-v<Version>-windows-x64.zip.sha256

    The bundle carries a RELEASE-MANIFEST.json and a SHA256SUMS.txt covering
    every file in the bundle except SHA256SUMS.txt itself. The zip entries use
    a fixed timestamp and sorted order so two builds from the same commit
    produce the same zip hash.

    The script refuses to package a dirty working tree unless -AllowDirty is
    passed, validates that Cargo.toml, web/package.json, Cargo.lock, the
    protocol version and the MSI script default all agree, and rejects
    forbidden file types (keys, certificates, databases, env files) before
    zipping. Build the inputs first:

      cargo build --workspace --release
      cmd /c "cd web && pnpm build"

.PARAMETER Version
    Semantic version MAJOR.MINOR.PATCH. Defaults to [workspace.package]
    version in Cargo.toml and must match every other version source.

.PARAMETER OutputRoot
    Directory for the bundle, zip and sidecar. Defaults to dist\release.

.PARAMETER RepoRoot
    Repository root. Defaults to two directories above this script.

.PARAMETER AllowDirty
    Package the current working tree even if git reports uncommitted changes.
    The manifest records "dirty": true so nobody mistakes it for a release from
    a committed tree.
#>
[CmdletBinding()]
param(
    [string]$Version,
    [string]$OutputRoot,
    [string]$RepoRoot = '',
    [switch]$AllowDirty
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) { $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot) }
$script:failures = New-Object System.Collections.Generic.List[string]

function Write-Line {
    param([string]$Line)
    Write-Host $Line
}
function Fail {
    param([string]$Message)
    $script:failures.Add($Message) | Out-Null
    Write-Line "FAIL $Message"
}
function Pass {
    param([string]$Message)
    Write-Line "PASS $Message"
}
function Get-WorkspaceVersion {
    param([string]$CargoPath)
    $lines = Get-Content -LiteralPath $CargoPath -Encoding UTF8
    $inSection = $false
    foreach ($line in $lines) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') {
            $inSection = ($Matches[1] -eq 'workspace.package')
            continue
        }
        if ($inSection -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    return $null
}
function Get-ProtocolVersion {
    param([string]$MetaPath)
    $text = Get-Content -LiteralPath $MetaPath -Raw -Encoding UTF8
    if ($text -match 'pub const PROTOCOL_VERSION:\s*u16\s*=\s*(\d+);') {
        return [int]$Matches[1]
    }
    return $null
}
function Get-TextHash {
    param([string]$Text)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($Text)
        $hash = $sha.ComputeHash($bytes)
        return ([BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
    } finally {
        $sha.Dispose()
    }
}
function Get-FileHashLower {
    param([string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}
function Write-Utf8NoBom {
    param([string]$Path, [string]$Text)
    $encoding = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Path, $Text, $encoding)
}
function Copy-RelativeFile {
    param([string]$Source, [string]$Destination, [string]$Label)
    if (-not (Test-Path -LiteralPath $Source -PathType Leaf)) {
        throw "missing required input: $Label ($Source)"
    }
    $parent = Split-Path -Parent $Destination
    if (-not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    Copy-Item -LiteralPath $Source -Destination $Destination -Force
}

$repo = (Resolve-Path -LiteralPath $RepoRoot).Path
if (-not $Version) {
    $Version = Get-WorkspaceVersion (Join-Path $repo 'Cargo.toml')
}
if (-not $Version -or $Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be MAJOR.MINOR.PATCH, got '$Version'"
}
$bundleName = "krida-v$Version-windows-x64"
if (-not $OutputRoot) {
    $OutputRoot = Join-Path $repo 'dist\release'
}
$OutputRoot = [System.IO.Path]::GetFullPath($OutputRoot)
$repoFull = [System.IO.Path]::GetFullPath($repo).TrimEnd('\')
if ($OutputRoot.TrimEnd('\') -ieq $repoFull -or
    $OutputRoot.TrimEnd('\') -ieq ([System.IO.Path]::GetPathRoot($OutputRoot).TrimEnd('\'))) {
    throw "OutputRoot must not be the repository root or a drive root: $OutputRoot"
}

Write-Line "KRIDA release bundle builder $Version"

# --- Version and source consistency ---------------------------------------
$cargoVersion = Get-WorkspaceVersion (Join-Path $repo 'Cargo.toml')
if ($cargoVersion -ne $Version) {
    Fail "Cargo.toml workspace version '$cargoVersion' does not match requested '$Version'"
} else {
    Pass "Cargo.toml workspace version is $Version"
}

$webPackagePath = Join-Path $repo 'web\package.json'
if (-not (Test-Path -LiteralPath $webPackagePath -PathType Leaf)) {
    Fail 'web/package.json is missing'
} else {
    $webPackage = Get-Content -LiteralPath $webPackagePath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($webPackage.version -ne $Version) {
        Fail "web/package.json version '$($webPackage.version)' does not match '$Version'"
    } else {
        Pass "web/package.json version is $Version"
    }
}

$lockPath = Join-Path $repo 'Cargo.lock'
if (-not (Test-Path -LiteralPath $lockPath -PathType Leaf)) {
    Fail 'Cargo.lock is missing'
} else {
    $lockText = Get-Content -LiteralPath $lockPath -Raw -Encoding UTF8
    $lockMatches = [regex]::Matches($lockText, '(?ms)name = "(krida-(?:core|agent|server))"\r?\nversion = "([^"]+)"')
    if ($lockMatches.Count -ne 3) {
        Fail "Cargo.lock should contain krida-core, krida-agent and krida-server (found $($lockMatches.Count) entries)"
    } else {
        $bad = @($lockMatches | Where-Object { $_.Groups[2].Value -ne $Version })
        if ($bad.Count -gt 0) {
            Fail "Cargo.lock package versions do not all equal '$Version'"
        } else {
            Pass "Cargo.lock krida package versions are $Version"
        }
    }
}

$msiScriptPath = Join-Path $repo 'scripts\package\build-agent-msi.ps1'
if (-not (Test-Path -LiteralPath $msiScriptPath -PathType Leaf)) {
    Fail 'scripts/package/build-agent-msi.ps1 is missing'
} else {
    $msiScriptText = Get-Content -LiteralPath $msiScriptPath -Raw -Encoding UTF8
    if (-not $msiScriptText.Contains("[string]`$Version = '$Version'")) {
        Fail "scripts/package/build-agent-msi.ps1 default -Version does not equal '$Version'"
    } else {
        Pass "MSI script default version is $Version"
    }
}

$protocolVersion = Get-ProtocolVersion (Join-Path $repo 'crates\krida-core\src\meta.rs')
if ($null -eq $protocolVersion) {
    Fail 'cannot read PROTOCOL_VERSION from crates/krida-core/src/meta.rs'
} else {
    Pass "Protocol version is $protocolVersion"
}

# --- Git provenance --------------------------------------------------------
$commit = $null
$sourceDateEpoch = $null
$dirty = $false
try {
    $commit = (& git -C $repo rev-parse HEAD 2>$null | Out-String).Trim()
    $sourceDateEpoch = (& git -C $repo show -s --format=%ct HEAD 2>$null | Out-String).Trim()
    $status = (& git -C $repo status --porcelain 2>$null | Out-String).Trim()
    $dirty = ($status.Length -gt 0)
    if ($LASTEXITCODE -ne 0) { throw 'git command failed' }
} catch {
    Fail "cannot read git provenance: $($_.Exception.Message)"
}
if ($commit -notmatch '^[0-9a-f]{40}$') {
    Fail "git commit is not a 40-character SHA: '$commit'"
} else {
    Pass "Git commit is $commit"
}
if ($dirty -and -not $AllowDirty) {
    Fail 'working tree is dirty; commit or pass -AllowDirty for a non-release test build'
} elseif ($dirty) {
    Write-Line 'WARN working tree is dirty; manifest will record dirty=true'
} else {
    Pass 'Working tree is clean'
}

# --- Inputs ----------------------------------------------------------------
$inputs = @(
    @{ Source = (Join-Path $repo 'target\release\krida-server.exe'); Dest = 'bin/krida-server.exe'; Label = 'release krida-server.exe' },
    @{ Source = (Join-Path $repo 'target\release\krida-bootstrap.exe'); Dest = 'bin/krida-bootstrap.exe'; Label = 'release krida-bootstrap.exe' },
    @{ Source = (Join-Path $repo 'target\release\krida-agent.exe'); Dest = 'bin/krida-agent.exe'; Label = 'release krida-agent.exe' },
    @{ Source = (Join-Path $repo 'crates\krida-agent\agent.toml.example'); Dest = 'config/agent.toml.example'; Label = 'agent.toml.example' },
    @{ Source = (Join-Path $repo 'deploy\windows\agent\KridaAgent.wxs'); Dest = 'deploy/windows/agent/KridaAgent.wxs'; Label = 'KridaAgent.wxs' },
    @{ Source = (Join-Path $repo 'scripts\release\verify-release.ps1'); Dest = 'scripts/release/verify-release.ps1'; Label = 'verify-release.ps1' },
    @{ Source = (Join-Path $repo 'README.md'); Dest = 'README.md'; Label = 'README.md' },
    @{ Source = (Join-Path $repo 'SECURITY.md'); Dest = 'SECURITY.md'; Label = 'SECURITY.md' },
    @{ Source = (Join-Path $repo 'LICENSE'); Dest = 'LICENSE'; Label = 'LICENSE' }
)
foreach ($input in $inputs) {
    if (-not (Test-Path -LiteralPath $input.Source -PathType Leaf)) {
        Fail "missing required input: $($input.Label) ($($input.Source))"
    }
}
$webSource = Join-Path $repo 'web\dist'
if (-not (Test-Path -LiteralPath (Join-Path $webSource 'index.html') -PathType Leaf)) {
    Fail "built dashboard missing at $webSource (run pnpm build in web/)"
}
$deployScripts = @(Get-ChildItem -LiteralPath (Join-Path $repo 'scripts\deploy') -Filter '*.ps1' -File -ErrorAction SilentlyContinue)
if ($deployScripts.Count -eq 0) { Fail 'scripts/deploy has no PowerShell scripts' }
$packageScripts = @(Get-ChildItem -LiteralPath (Join-Path $repo 'scripts\package') -Filter '*.ps1' -File -ErrorAction SilentlyContinue)
if ($packageScripts.Count -eq 0) { Fail 'scripts/package has no PowerShell scripts' }
$docSources = @(Get-ChildItem -LiteralPath (Join-Path $repo 'docs') -Filter '*.md' -File -ErrorAction SilentlyContinue)
if ($docSources.Count -eq 0) { Fail 'docs has no Markdown guides' }
$requiredDocs = @('INSTALLATION.md', 'ADMINISTRATION.md', 'TROUBLESHOOTING.md', 'DEPLOYMENT.md', 'VERSIONING.md', 'DEMO_ENVIRONMENT.md', 'SUPPORT.md', 'MOBILE_ARCHITECTURE.md', 'RELEASES.md')
foreach ($doc in $requiredDocs) {
    if (-not (Test-Path -LiteralPath (Join-Path $repo "docs\$doc") -PathType Leaf)) {
        Fail "missing required guide docs/$doc"
    }
}

if ($script:failures.Count -gt 0) {
    Write-Line "FAIL build aborted with $($script:failures.Count) error(s)"
    exit 1
}

# --- Stage the bundle ------------------------------------------------------
if (-not (Test-Path -LiteralPath $OutputRoot)) {
    New-Item -ItemType Directory -Force -Path $OutputRoot | Out-Null
}
$stageDir = Join-Path $OutputRoot $bundleName
$zipPath = Join-Path $OutputRoot "$bundleName.zip"
$sidecarPath = "$zipPath.sha256"
foreach ($stale in @($stageDir, $zipPath, $sidecarPath)) {
    if (Test-Path -LiteralPath $stale) {
        Remove-Item -LiteralPath $stale -Recurse -Force
    }
}
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

try {
    foreach ($input in $inputs) {
        Copy-RelativeFile -Source $input.Source -Destination (Join-Path $stageDir $input.Dest) -Label $input.Label
    }
    Copy-Item -LiteralPath $webSource -Destination (Join-Path $stageDir 'web') -Recurse -Force
    foreach ($scriptFile in $deployScripts) {
        Copy-RelativeFile -Source $scriptFile.FullName -Destination (Join-Path $stageDir "scripts\deploy\$($scriptFile.Name)") -Label $scriptFile.Name
    }
    foreach ($scriptFile in $packageScripts) {
        Copy-RelativeFile -Source $scriptFile.FullName -Destination (Join-Path $stageDir "scripts\package\$($scriptFile.Name)") -Label $scriptFile.Name
    }
    foreach ($docFile in $docSources) {
        Copy-RelativeFile -Source $docFile.FullName -Destination (Join-Path $stageDir "docs\$($docFile.Name)") -Label $docFile.Name
    }

    $manifest = [ordered]@{
        product = 'KRIDA'
        version = $Version
        tag = "v$Version"
        protocol_version = $protocolVersion
        target = 'windows-x64'
        git_commit = $commit
        source_date_epoch = $sourceDateEpoch
        dirty = $dirty
        layout = [ordered]@{
            binaries = 'bin/'
            dashboard = 'web/'
            agent_config_template = 'config/agent.toml.example'
            deployment_scripts = 'scripts/deploy/'
            packaging_scripts = 'scripts/package/'
            docs = 'docs/'
        }
    }
    $manifestJson = ($manifest | ConvertTo-Json -Depth 4) + "`n"
    Write-Utf8NoBom -Path (Join-Path $stageDir 'RELEASE-MANIFEST.json') -Text $manifestJson

    # Reject forbidden artefacts before hashing so a mistake cannot be signed
    # off by its own checksum.
    $forbiddenExtensions = @('.pem', '.key', '.crt', '.pfx', '.p12', '.db', '.sqlite', '.sqlite3', '.dump', '.log')
    $forbiddenNames = @('.env', 'server.env', 'credential.bin')
    $stageFiles = @(Get-ChildItem -LiteralPath $stageDir -Recurse -File)
    $forbidden = New-Object System.Collections.Generic.List[string]
    foreach ($file in $stageFiles) {
        $rel = $file.FullName.Substring($stageDir.Length).TrimStart('\').Replace('\', '/')
        if ($forbiddenExtensions -contains $file.Extension.ToLowerInvariant() -or
            $forbiddenNames -contains $file.Name.ToLowerInvariant() -or
            $rel -match '(^|/)\.git(/|$)') {
            $forbidden.Add($rel) | Out-Null
        }
    }
    if ($forbidden.Count -gt 0) {
        throw ("forbidden files in bundle: " + ($forbidden -join ', '))
    }
    Pass "Staged $($stageFiles.Count) files with no forbidden extensions"

    # SHA256SUMS.txt covers every staged file except itself, sorted by path.
    $sumPaths = New-Object System.Collections.Generic.List[string]
    foreach ($file in $stageFiles) {
        $rel = $file.FullName.Substring($stageDir.Length).TrimStart('\').Replace('\', '/')
        if ($rel -eq 'SHA256SUMS.txt') { continue }
        $sumPaths.Add($rel) | Out-Null
    }
    $sumPaths.Sort([System.StringComparer]::Ordinal)
    $sumBuilder = New-Object System.Text.StringBuilder
    foreach ($rel in $sumPaths) {
        $full = Join-Path $stageDir ($rel.Replace('/', '\'))
        $hash = Get-FileHashLower $full
        [void]$sumBuilder.Append("$hash  $rel`n")
    }
    $sumText = $sumBuilder.ToString()
    $sumPath = Join-Path $stageDir 'SHA256SUMS.txt'
    Write-Utf8NoBom -Path $sumPath -Text $sumText
    Pass "SHA256SUMS.txt covers $($sumPaths.Count) files"

    # Deterministic zip: sorted entries, fixed timestamp, forward-slash names.
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zipEntries = New-Object System.Collections.Generic.List[string]
    $zipEntries.Add('SHA256SUMS.txt') | Out-Null
    foreach ($rel in $sumPaths) { $zipEntries.Add($rel) | Out-Null }
    $zipEntries.Sort([System.StringComparer]::Ordinal)
    $fixedTime = New-Object System.DateTimeOffset(2000, 1, 1, 0, 0, 0, [System.TimeSpan]::Zero)
    $stream = [System.IO.File]::Open($zipPath, [System.IO.FileMode]::CreateNew)
    try {
        $archive = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            foreach ($rel in $zipEntries) {
                $full = Join-Path $stageDir ($rel.Replace('/', '\'))
                $entry = $archive.CreateEntry("$bundleName/$rel", [System.IO.Compression.CompressionLevel]::Optimal)
                $entry.LastWriteTime = $fixedTime
                $inputStream = [System.IO.File]::OpenRead($full)
                try {
                    $entryStream = $entry.Open()
                    try { $inputStream.CopyTo($entryStream) } finally { $entryStream.Dispose() }
                } finally {
                    $inputStream.Dispose()
                }
            }
        } finally {
            $archive.Dispose()
        }
    } finally {
        $stream.Dispose()
    }
    $zipHash = Get-FileHashLower $zipPath
    Write-Utf8NoBom -Path $sidecarPath -Text ("$zipHash  $bundleName.zip`n")
    Pass "Built $bundleName.zip ($((Get-Item -LiteralPath $zipPath).Length) bytes)"
    Pass "SHA-256 $zipHash"

    Write-Line "bundle_dir : $stageDir"
    Write-Line "bundle_zip : $zipPath"
    Write-Line "checksum   : $sidecarPath"
} catch {
    Fail $_.Exception.Message
    Write-Line "FAIL build aborted with $($script:failures.Count) error(s)"
    exit 1
}
