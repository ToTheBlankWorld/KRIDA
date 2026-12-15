#requires -Version 5.1
<#
.SYNOPSIS
    Verifies a KRIDA release bundle or zip against its checksums and manifest.

.DESCRIPTION
    Checks:
      - the zip sidecar hash and safe zip entry paths (when verifying a zip);
      - every file listed in SHA256SUMS.txt matches its lower-case SHA-256;
      - no unlisted file exists and no listed file is missing;
      - RELEASE-MANIFEST.json names KRIDA, the expected version/tag/target and
        a numeric protocol version and 40-character commit;
      - required release files are present;
      - forbidden artefacts (keys, certificates, databases, env files, logs)
        are absent and no text file carries a private-key block.

    Exits 1 if any check fails, printing PASS/FAIL lines for each assertion.

.PARAMETER BundleDir
    Extracted bundle directory to verify. When omitted with -ZipPath, the zip
    is verified and extracted to a temporary directory for directory checks.

.PARAMETER ZipPath
    Release zip to verify against <ZipPath>.sha256 before extracting.

.PARAMETER ReleaseDir
    Directory holding the bundle directory and zip when neither -BundleDir
    nor -ZipPath is given. Defaults to dist\release.

.PARAMETER Version
    Expected version. Defaults to the workspace version in Cargo.toml.

.PARAMETER RepoRoot
    Repository root used for the default paths and version. Defaults to two
    directories above this script.
#>
[CmdletBinding()]
param(
    [string]$BundleDir,
    [string]$ZipPath,
    [string]$ReleaseDir,
    [string]$Version,
    [string]$RepoRoot = ''
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) { $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot) }
$script:failures = New-Object System.Collections.Generic.List[string]
$script:passes = 0

function Write-Line {
    param([string]$Line)
    Write-Host $Line
}
function Pass {
    param([string]$Message)
    $script:passes++
    Write-Line "PASS $Message"
}
function Fail {
    param([string]$Message)
    $script:failures.Add($Message) | Out-Null
    Write-Line "FAIL $Message"
}
function Get-WorkspaceVersion {
    param([string]$CargoPath)
    if (-not (Test-Path -LiteralPath $CargoPath -PathType Leaf)) { return $null }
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
function Get-FileHashLower {
    param([string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}
function Test-SafeRelativePath {
    param([string]$RelativePath)
    if ([string]::IsNullOrWhiteSpace($RelativePath)) { return $false }
    if ($RelativePath.StartsWith('/') -or $RelativePath.StartsWith('\')) { return $false }
    if ($RelativePath -match '^[A-Za-z]:') { return $false }
    if ($RelativePath.Contains('\')) { return $false }
    $segments = $RelativePath.Split('/')
    foreach ($segment in $segments) {
        if ($segment -eq '' -or $segment -eq '.' -or $segment -eq '..') { return $false }
    }
    return $true
}
function Verify-BundleDirectory {
    param([string]$Directory, [string]$ExpectedVersion)

    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) {
        Fail "bundle directory not found: $Directory"
        return
    }
    $root = (Resolve-Path -LiteralPath $Directory).Path.TrimEnd('\')
    Pass "Bundle directory exists: $root"

    $manifestPath = Join-Path $root 'RELEASE-MANIFEST.json'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        Fail 'RELEASE-MANIFEST.json is missing'
    } else {
        try {
            $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
            $manifestOk = $true
            if ($manifest.product -ne 'KRIDA') { Fail "manifest product is '$($manifest.product)'"; $manifestOk = $false }
            if ($manifest.version -notmatch '^\d+\.\d+\.\d+$') { Fail "manifest version is not semver: '$($manifest.version)'"; $manifestOk = $false }
            if ($ExpectedVersion -and $manifest.version -ne $ExpectedVersion) {
                Fail "manifest version '$($manifest.version)' does not match expected '$ExpectedVersion'"
                $manifestOk = $false
            }
            if ($manifest.tag -ne "v$($manifest.version)") {
                Fail "manifest tag '$($manifest.tag)' does not match version '$($manifest.version)'"
                $manifestOk = $false
            }
            if ($manifest.target -ne 'windows-x64') { Fail "manifest target is '$($manifest.target)'"; $manifestOk = $false }
            if (-not ($manifest.protocol_version -is [int] -or $manifest.protocol_version -is [long]) -or $manifest.protocol_version -lt 1) {
                Fail "manifest protocol_version is invalid: '$($manifest.protocol_version)'"
                $manifestOk = $false
            }
            if ($manifest.git_commit -notmatch '^[0-9a-f]{40}$') {
                Fail "manifest git_commit is not a 40-character SHA: '$($manifest.git_commit)'"
                $manifestOk = $false
            }
            if ($manifestOk) {
                Pass "Manifest names KRIDA $($manifest.version), target windows-x64, protocol $($manifest.protocol_version), commit $($manifest.git_commit)"
            }
        } catch {
            Fail "RELEASE-MANIFEST.json is not valid JSON: $($_.Exception.Message)"
        }
    }

    $required = @(
        'bin/krida-server.exe',
        'bin/krida-bootstrap.exe',
        'bin/krida-agent.exe',
        'web/index.html',
        'config/agent.toml.example',
        'deploy/windows/agent/KridaAgent.wxs',
        'scripts/deploy/install-server.ps1',
        'scripts/deploy/backup-database.ps1',
        'scripts/package/build-agent-msi.ps1',
        'scripts/release/verify-release.ps1',
        'docs/INSTALLATION.md',
        'docs/ADMINISTRATION.md',
        'docs/TROUBLESHOOTING.md',
        'docs/DEPLOYMENT.md',
        'docs/VERSIONING.md',
        'docs/DEMO_ENVIRONMENT.md',
        'docs/SUPPORT.md',
        'docs/MOBILE_ARCHITECTURE.md',
        'docs/RELEASES.md',
        'README.md',
        'LICENSE'
    )
    $missingRequired = @()
    foreach ($rel in $required) {
        if (-not (Test-Path -LiteralPath (Join-Path $root ($rel.Replace('/', '\'))) -PathType Leaf)) {
            $missingRequired += $rel
        }
    }
    if ($missingRequired.Count -gt 0) {
        Fail ("required files missing: " + ($missingRequired -join ', '))
    } else {
        Pass "All $($required.Count) required files are present"
    }

    $sumPath = Join-Path $root 'SHA256SUMS.txt'
    $listed = New-Object 'System.Collections.Generic.HashSet[string]'
    if (-not (Test-Path -LiteralPath $sumPath -PathType Leaf)) {
        Fail 'SHA256SUMS.txt is missing'
    } else {
        $lines = @(Get-Content -LiteralPath $sumPath -Encoding UTF8)
        $hashChecked = 0
        $lineNumber = 0
        foreach ($line in $lines) {
            $lineNumber++
            if ($line -eq '') { continue }
            if ($line -notmatch '^([0-9a-f]{64})  (.+)$') {
                Fail "SHA256SUMS.txt line $lineNumber is malformed"
                continue
            }
            $expected = $Matches[1]
            $rel = $Matches[2]
            if (-not (Test-SafeRelativePath $rel)) {
                Fail "SHA256SUMS.txt line $lineNumber has an unsafe path: $rel"
                continue
            }
            if (-not $listed.Add($rel)) {
                Fail "SHA256SUMS.txt lists $rel more than once"
                continue
            }
            $full = Join-Path $root ($rel.Replace('/', '\'))
            if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
                Fail "listed file is missing: $rel"
                continue
            }
            $actual = Get-FileHashLower $full
            if ($actual -ne $expected) {
                Fail "SHA-256 mismatch for $rel (expected $expected, got $actual)"
            } else {
                $hashChecked++
            }
        }
        if ($hashChecked -gt 0) {
            Pass "SHA-256 matches for $hashChecked listed files"
        }
    }

    $allFiles = @(Get-ChildItem -LiteralPath $root -Recurse -File)
    $unlisted = New-Object System.Collections.Generic.List[string]
    foreach ($file in $allFiles) {
        $rel = $file.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/')
        if ($rel -eq 'SHA256SUMS.txt') { continue }
        if (-not $listed.Contains($rel)) { $unlisted.Add($rel) | Out-Null }
    }
    if ($unlisted.Count -gt 0) {
        Fail ("unlisted files present: " + ($unlisted -join ', '))
    } elseif ($listed.Count -gt 0) {
        Pass 'No unlisted files are present'
    }

    $forbiddenExtensions = @('.pem', '.key', '.crt', '.pfx', '.p12', '.db', '.sqlite', '.sqlite3', '.dump', '.log')
    $forbiddenNames = @('.env', 'server.env', 'credential.bin')
    $forbidden = New-Object System.Collections.Generic.List[string]
    foreach ($file in $allFiles) {
        $rel = $file.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/')
        if ($forbiddenExtensions -contains $file.Extension.ToLowerInvariant() -or
            $forbiddenNames -contains $file.Name.ToLowerInvariant() -or
            $rel -match '(^|/)\.git(/|$)') {
            $forbidden.Add($rel) | Out-Null
        }
    }
    if ($forbidden.Count -gt 0) {
        Fail ("forbidden files present: " + ($forbidden -join ', '))
    } else {
        Pass 'No forbidden key, certificate, database, env or log files'
    }

    $textExtensions = @('.md', '.txt', '.json', '.toml', '.example', '.ps1', '.wxs', '.yml', '.yaml', '.css', '.js', '.html')
    $secretHits = New-Object System.Collections.Generic.List[string]
    foreach ($file in $allFiles) {
        if ($file.Name -eq 'SHA256SUMS.txt') { continue }
        $extension = $file.Extension.ToLowerInvariant()
        if ($textExtensions -notcontains $extension -and $file.Name -ne 'LICENSE' -and $file.Name -ne '.gitignore') {
            continue
        }
        if ($file.Length -gt 2000000) { continue }
        $text = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 -ErrorAction SilentlyContinue
        if ($null -eq $text) { continue }
        # Assembled at run time so this script does not itself contain a
        # literal key header line (the repository secret scan flags those).
        $keyBegin = ('-----' + 'BEGIN')
        $keyLabel = ('PRIVATE KEY' + '-----')
        if ($text.Contains($keyBegin) -and $text.Contains($keyLabel)) {
            $rel = $file.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/')
            $secretHits.Add($rel) | Out-Null
        }
    }
    if ($secretHits.Count -gt 0) {
        Fail ("private-key material found in: " + ($secretHits -join ', '))
    } else {
        Pass 'No private-key markers in text files'
    }
}

function Expand-ReleaseZip {
    param([string]$ArchivePath, [string]$Destination)
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $destRoot = [System.IO.Path]::GetFullPath($Destination).TrimEnd('\')
    $stream = [System.IO.File]::OpenRead($ArchivePath)
    $extractedRoot = $null
    try {
        $archive = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Read)
        try {
            foreach ($entry in $archive.Entries) {
                $name = $entry.FullName.Replace('\', '/')
                if ($name.EndsWith('/')) { continue }
                if (-not (Test-SafeRelativePath ($name.TrimEnd('/')))) {
                    Fail "zip entry has an unsafe path: $($entry.FullName)"
                    return $null
                }
                $parts = $name.Split('/')
                if ($extractedRoot -eq $null) {
                    if ($parts.Count -lt 2) {
                        Fail "zip entry is not under a bundle root: $($entry.FullName)"
                        return $null
                    }
                    $extractedRoot = $parts[0]
                } elseif ($parts[0] -ne $extractedRoot) {
                    Fail "zip mixes top-level roots: $($entry.FullName)"
                    return $null
                }
                $target = Join-Path $destRoot ($name.Replace('/', '\'))
                $fullTarget = [System.IO.Path]::GetFullPath($target)
                if (-not $fullTarget.StartsWith($destRoot + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
                    Fail "zip entry escapes destination: $($entry.FullName)"
                    return $null
                }
                $parent = Split-Path -Parent $fullTarget
                if (-not (Test-Path -LiteralPath $parent)) {
                    New-Item -ItemType Directory -Force -Path $parent | Out-Null
                }
                $in = $entry.Open()
                $out = [System.IO.File]::Open($fullTarget, [System.IO.FileMode]::CreateNew)
                try { $in.CopyTo($out) } finally { $out.Dispose(); $in.Dispose() }
            }
        } finally {
            $archive.Dispose()
        }
    } finally {
        $stream.Dispose()
    }
    if ($extractedRoot) {
        Pass "Zip entries are rooted under $extractedRoot with no unsafe paths"
        return (Join-Path $destRoot $extractedRoot)
    }
    Fail 'zip archive is empty'
    return $null
}

$repo = (Resolve-Path -LiteralPath $RepoRoot).Path
if (-not $Version) {
    $Version = Get-WorkspaceVersion (Join-Path $repo 'Cargo.toml')
}
if (-not $Version -or $Version -notmatch '^\d+\.\d+\.\d+$') {
    Fail "expected version must be MAJOR.MINOR.PATCH, got '$Version'"
    exit 1
}
$bundleName = "krida-v$Version-windows-x64"

if (-not $BundleDir -and -not $ZipPath) {
    if (-not $ReleaseDir) { $ReleaseDir = Join-Path $repo 'dist\release' }
    $ReleaseDir = [System.IO.Path]::GetFullPath($ReleaseDir)
    $BundleDir = Join-Path $ReleaseDir $bundleName
    $ZipPath = Join-Path $ReleaseDir "$bundleName.zip"
}

if ($ZipPath) {
    if (-not (Test-Path -LiteralPath $ZipPath -PathType Leaf)) {
        Fail "release zip not found: $ZipPath"
    } else {
        $sidecar = "$ZipPath.sha256"
        if (-not (Test-Path -LiteralPath $sidecar -PathType Leaf)) {
            Fail "zip checksum sidecar not found: $sidecar"
        } else {
            $sidecarLine = (Get-Content -LiteralPath $sidecar -TotalCount 1 -Encoding UTF8)
            if ($sidecarLine -notmatch '^([0-9a-f]{64})  (.+)$') {
                Fail "zip checksum sidecar is malformed: $sidecar"
            } else {
                $expectedZipHash = $Matches[1]
                $actualZipHash = Get-FileHashLower $ZipPath
                if ($actualZipHash -ne $expectedZipHash) {
                    Fail "zip SHA-256 mismatch (expected $expectedZipHash, got $actualZipHash)"
                } else {
                    Pass "Zip SHA-256 matches sidecar: $actualZipHash"
                }
            }
        }
        if (-not $BundleDir) {
            $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) "krida-verify-$([guid]::NewGuid().ToString('N'))"
            New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
            try {
                $extracted = Expand-ReleaseZip -ArchivePath $ZipPath -Destination $tempRoot
                if ($extracted) {
                    Verify-BundleDirectory -Directory $extracted -ExpectedVersion $Version
                }
            } finally {
                Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }
}

if ($BundleDir) {
    Verify-BundleDirectory -Directory $BundleDir -ExpectedVersion $Version
}

if ($script:failures.Count -gt 0) {
    Write-Line "FAIL verification failed with $($script:failures.Count) error(s) ($($script:passes) passed)"
    exit 1
}
Write-Line "PASS verification succeeded ($($script:passes) checks)"
