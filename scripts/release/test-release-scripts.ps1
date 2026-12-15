#requires -Version 5.1
<#
.SYNOPSIS
    Tests the KRIDA release tooling: build, determinism, verification and tamper detection.

.DESCRIPTION
    Prerequisites: release binaries built (cargo build --workspace --release),
    dashboard built (pnpm build in web/) and the current version built into
    Cargo.toml/Cargo.lock/web/package.json.

    The script never edits source files. It builds into temporary output roots
    under %TEMP%, verifies positive and negative cases, and cleans up unless
    -KeepTemp is given.

    Checks:
      - PowerShell AST parse for scripts/release, scripts/deploy and scripts/package;
      - credential-shape scan of the Stage 15 release documentation and scripts;
      - valid build produces bundle, zip and sidecar; verify-release passes for the
        bundle directory and for the zip;
      - rebuilding into the same and a separate output root yields the same zip SHA-256;
      - tampered listed file, unlisted file, missing file, corrupt manifest,
        forbidden .key file and corrupt zip sidecar are each rejected non-zero;
      - a wrong requested -Version fails the build before staging anything;
      - a wrong expected -Version fails verify-release.

.PARAMETER RepoRoot
    Repository root. Defaults to two directories above this script.

.PARAMETER KeepTemp
    Keep the temporary build/negative-test directory and print its path.
#>
[CmdletBinding()]
param(
    [string]$RepoRoot = '',
    [switch]$KeepTemp
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) { $RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot) }
$script:passes = 0
$script:failures = New-Object System.Collections.Generic.List[string]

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
function Assert-True {
    param([bool]$Condition, [string]$Message)
    if ($Condition) { Pass $Message } else { Fail $Message }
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
function Get-FileHashLower {
    param([string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}
function Invoke-Child {
    param(
        [string]$ScriptPath,
        [string[]]$Arguments
    )
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $raw = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $ScriptPath @Arguments 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    $text = (@($raw) | ForEach-Object { $_.ToString() }) -join "`n"
    return [pscustomobject]@{ ExitCode = $code; Output = $text }
}
function Copy-BundleForTest {
    param([string]$Source, [string]$Destination)
    Copy-Item -LiteralPath $Source -Destination $Destination -Recurse -Force
    return $Destination
}
function Get-RelativeFiles {
    param([string]$Root)
    $rootFull = (Resolve-Path -LiteralPath $Root).Path.TrimEnd('\')
    return @(Get-ChildItem -LiteralPath $rootFull -Recurse -File | ForEach-Object {
        $_.FullName.Substring($rootFull.Length).TrimStart('\').Replace('\', '/')
    })
}
function Find-CredentialShapes {
    param([string[]]$Paths)
    $found = New-Object System.Collections.Generic.List[string]
    $keyBegin = ('-----' + 'BEGIN')
    $keyLabel = ('PRIVATE KEY' + '-----')
    $scheme = ('postgres' + '://')
    $dbPattern = [regex]::Escape($scheme) + '[^\s"''/@]+:[^\s"''/@]+@'
    $tokenPrefixes = @(
        @('AK' + 'IA', 16, 'AWS access key id'),
        @('gh' + 'p_', 36, 'GitHub personal access token'),
        @('gh' + 'o_', 36, 'GitHub OAuth token'),
        @('github' + '_pat_', 20, 'GitHub fine-grained token'),
        @('xo' + 'xb-', 20, 'Slack bot token'),
        @('xo' + 'xp-', 20, 'Slack user token'),
        @('AI' + 'za', 35, 'Google API key'),
        @('np' + 'm_', 30, 'npm token'),
        @('sk-' + 'ant-', 20, 'Anthropic API key'),
        @('sk_' + 'live_', 10, 'Stripe live key')
    )
    foreach ($path in $Paths) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
        $relative = $path.Substring($script:repo.Length).TrimStart('\')
        $lineNumber = 0
        foreach ($line in (Get-Content -LiteralPath $path -Encoding UTF8)) {
            $lineNumber++
            if ($line.Contains($keyBegin) -and $line.Contains($keyLabel)) {
                $found.Add("${relative}:${lineNumber} private key block") | Out-Null
            }
            foreach ($entry in $tokenPrefixes) {
                $prefix = $entry[0]
                $minimum = [int]$entry[1]
                $fromIndex = 0
                while (($at = $line.IndexOf($prefix, $fromIndex, [System.StringComparison]::Ordinal)) -ge 0) {
                    $start = $at + $prefix.Length
                    $run = 0
                    while (($start + $run) -lt $line.Length) {
                        $ch = $line[$start + $run]
                        if ([char]::IsLetterOrDigit($ch) -or $ch -eq '_' -or $ch -eq '-') { $run++ } else { break }
                    }
                    if ($run -ge $minimum) {
                        $found.Add("${relative}:${lineNumber} $($entry[2])") | Out-Null
                        break
                    }
                    $fromIndex = $start
                }
            }
            if ([regex]::IsMatch($line, $dbPattern)) {
                $found.Add("${relative}:${lineNumber} database URL with password") | Out-Null
            }
            if ($line.Contains('eyJ')) {
                $at = $line.IndexOf('eyJ')
                $candidate = $line.Substring($at)
                $parts = $candidate.Split('.')
                if ($parts.Length -ge 3 -and $parts[0].Length -ge 13 -and $parts[1].Length -ge 10) {
                    $sigRun = 0
                    while ($sigRun -lt $parts[2].Length) {
                        $ch = $parts[2][$sigRun]
                        if ([char]::IsLetterOrDigit($ch) -or $ch -eq '_' -or $ch -eq '-') { $sigRun++ } else { break }
                    }
                    if ($sigRun -ge 10) {
                        $found.Add("${relative}:${lineNumber} JSON Web Token") | Out-Null
                    }
                }
            }
        }
    }
    return $found
}

$script:repo = (Resolve-Path -LiteralPath $RepoRoot).Path
$version = Get-WorkspaceVersion (Join-Path $script:repo 'Cargo.toml')
if (-not $version -or $version -notmatch '^\d+\.\d+\.\d+$') {
    Write-Line "FAIL cannot read workspace version from Cargo.toml"
    exit 1
}
$buildScript = Join-Path $script:repo 'scripts\release\build-release.ps1'
$verifyScript = Join-Path $script:repo 'scripts\release\verify-release.ps1'
$testScript = Join-Path $script:repo 'scripts\release\test-release-scripts.ps1'
$bundleName = "krida-v$version-windows-x64"

Write-Line "KRIDA release script tests (version $version)"

# --- Preconditions ----------------------------------------------------------
$missingInputs = @()
foreach ($rel in @('target\release\krida-server.exe', 'target\release\krida-bootstrap.exe',
                   'target\release\krida-agent.exe', 'web\dist\index.html')) {
    if (-not (Test-Path -LiteralPath (Join-Path $script:repo $rel) -PathType Leaf)) {
        $missingInputs += $rel
    }
}
if ($missingInputs.Count -gt 0) {
    Write-Line ("FAIL missing build inputs: " + ($missingInputs -join ', ') +
        " (run cargo build --workspace --release and pnpm build in web/)")
    exit 1
}

# --- 1. PowerShell syntax / AST parse --------------------------------------
$astFailed = 0
$astCount = 0
foreach ($folder in @('scripts\release', 'scripts\deploy', 'scripts\package')) {
    $full = Join-Path $script:repo $folder
    foreach ($file in @(Get-ChildItem -LiteralPath $full -Filter '*.ps1' -File -ErrorAction SilentlyContinue)) {
        $astCount++
        $tokens = $null
        $parseErrors = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$parseErrors)
        if ($parseErrors -and $parseErrors.Count -gt 0) {
            $astFailed++
            Fail "AST parse $($file.Name): $($parseErrors[0].Message)"
        }
    }
}
Assert-True ($astFailed -eq 0 -and $astCount -gt 0) "PowerShell AST parse passed for $astCount scripts"

# --- 2. Credential-shape scan on Stage 15 files ----------------------------
$scanFiles = New-Object System.Collections.Generic.List[string]
foreach ($doc in @('INSTALLATION.md', 'ADMINISTRATION.md', 'TROUBLESHOOTING.md', 'VERSIONING.md',
                   'DEMO_ENVIRONMENT.md', 'SUPPORT.md', 'MOBILE_ARCHITECTURE.md', 'RELEASES.md')) {
    $scanFiles.Add((Join-Path $script:repo "docs\$doc")) | Out-Null
}
foreach ($file in @(Get-ChildItem -LiteralPath (Join-Path $script:repo 'scripts\release') -Filter '*.ps1' -File)) {
    $scanFiles.Add($file.FullName) | Out-Null
}
$shapes = @(Find-CredentialShapes -Paths $scanFiles.ToArray())
if ($shapes.Count -gt 0) {
    Fail ("credential-shaped strings found: " + ($shapes -join '; '))
} else {
    Pass "No credential-shaped strings in $($scanFiles.Count) Stage 15 documentation/script files"
}

# --- 3. Valid build, verify and determinism --------------------------------
$tempBase = Join-Path ([System.IO.Path]::GetTempPath()) ("krida-release-test-" + [guid]::NewGuid().ToString('N'))
$outA = Join-Path $tempBase 'a'
$outB = Join-Path $tempBase 'b'
$outWrong = Join-Path $tempBase 'wrong'
New-Item -ItemType Directory -Force -Path $tempBase | Out-Null

$buildArgs = @('-Version', $version, '-OutputRoot', $outA, '-RepoRoot', $script:repo, '-AllowDirty')
$first = Invoke-Child -ScriptPath $buildScript -Arguments $buildArgs
if ($first.ExitCode -ne 0) {
    Fail "valid build failed (exit $($first.ExitCode)):`n$($first.Output)"
} else {
    Pass 'Valid build exited 0'
}

$stageA = Join-Path $outA $bundleName
$zipA = Join-Path $outA "$bundleName.zip"
$sidecarA = "$zipA.sha256"
$built = $false
if ((Test-Path -LiteralPath $stageA -PathType Container) -and
    (Test-Path -LiteralPath $zipA -PathType Leaf) -and
    (Test-Path -LiteralPath $sidecarA -PathType Leaf)) {
    $built = $true
    Pass 'Build produced bundle directory, zip and .sha256 sidecar'
} else {
    Fail 'Build output is incomplete (bundle, zip or sidecar missing)'
}

if ($built) {
    $manifest = Get-Content -LiteralPath (Join-Path $stageA 'RELEASE-MANIFEST.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Assert-True ($manifest.product -eq 'KRIDA') 'Manifest product is KRIDA'
    Assert-True ($manifest.version -eq $version -and $manifest.tag -eq "v$version") 'Manifest version and tag match'
    Assert-True ($manifest.git_commit -match '^[0-9a-f]{40}$') 'Manifest records a 40-character git commit'
    Assert-True ($manifest.protocol_version -ge 1) 'Manifest records a protocol version'
    $listed = @(Get-Content -LiteralPath (Join-Path $stageA 'SHA256SUMS.txt') -Encoding UTF8 | Where-Object { $_ -ne '' })
    $actualFiles = @(Get-RelativeFiles -Root $stageA | Where-Object { $_ -ne 'SHA256SUMS.txt' })
    Assert-True ($listed.Count -eq $actualFiles.Count) "SHA256SUMS.txt lists all $($actualFiles.Count) non-self files"
    $sidecarLine = Get-Content -LiteralPath $sidecarA -TotalCount 1 -Encoding UTF8
    $zipHash = Get-FileHashLower $zipA
    Assert-True ($sidecarLine -match "^$zipHash  $([regex]::Escape($bundleName))\.zip$") 'Zip sidecar matches zip SHA-256'

    $verifyZip = Invoke-Child -ScriptPath $verifyScript -Arguments @(
        '-Version', $version, '-ZipPath', $zipA, '-RepoRoot', $script:repo)
    Assert-True ($verifyZip.ExitCode -eq 0 -and $verifyZip.Output -notmatch '(?m)^FAIL ') 'verify-release accepts the built zip'
    if ($verifyZip.ExitCode -ne 0) { Write-Line $verifyZip.Output }

    $verifyDir = Invoke-Child -ScriptPath $verifyScript -Arguments @(
        '-Version', $version, '-BundleDir', $stageA, '-RepoRoot', $script:repo)
    Assert-True ($verifyDir.ExitCode -eq 0 -and $verifyDir.Output -notmatch '(?m)^FAIL ') 'verify-release accepts the bundle directory'
    if ($verifyDir.ExitCode -ne 0) { Write-Line $verifyDir.Output }

    # Repeat build into the same output root.
    $second = Invoke-Child -ScriptPath $buildScript -Arguments $buildArgs
    $hash2 = if (Test-Path -LiteralPath $zipA -PathType Leaf) { Get-FileHashLower $zipA } else { '' }
    Assert-True ($second.ExitCode -eq 0 -and $hash2 -eq $zipHash) 'Rebuild into same output root reproduces the same zip SHA-256'

    # Build into a separate output root.
    $third = Invoke-Child -ScriptPath $buildScript -Arguments @(
        '-Version', $version, '-OutputRoot', $outB, '-RepoRoot', $script:repo, '-AllowDirty')
    $zipB = Join-Path $outB "$bundleName.zip"
    $hashB = if (Test-Path -LiteralPath $zipB -PathType Leaf) { Get-FileHashLower $zipB } else { '' }
    Assert-True ($third.ExitCode -eq 0 -and $hashB -eq $zipHash) 'Build into a separate output root produces the same zip SHA-256'
    Assert-True ((Get-FileHashLower (Join-Path $stageA 'SHA256SUMS.txt')) -eq
                 (Get-FileHashLower (Join-Path (Join-Path $outB $bundleName) 'SHA256SUMS.txt'))) 'SHA256SUMS.txt is identical across output roots'

    # --- 4. Negative verification cases -----------------------------------
    $cases = Join-Path $tempBase 'cases'
    New-Item -ItemType Directory -Force -Path $cases | Out-Null

    $tamper = Copy-BundleForTest -Source $stageA -Destination (Join-Path $cases 'tampered')
    Add-Content -LiteralPath (Join-Path $tamper 'README.md') -Value 'tampered' -Encoding UTF8
    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', $version, '-BundleDir', $tamper, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'SHA-256 mismatch') 'Tampered listed file is rejected with SHA-256 mismatch'

    $extra = Copy-BundleForTest -Source $stageA -Destination (Join-Path $cases 'extra')
    Set-Content -LiteralPath (Join-Path $extra 'extra.txt') -Value 'unlisted' -Encoding ASCII
    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', $version, '-BundleDir', $extra, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'unlisted files present') 'Unlisted file is rejected'

    $missing = Copy-BundleForTest -Source $stageA -Destination (Join-Path $cases 'missing')
    Remove-Item -LiteralPath (Join-Path $missing 'bin\krida-server.exe') -Force
    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', $version, '-BundleDir', $missing, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'listed file is missing|required files missing') 'Missing required file is rejected'

    $badManifest = Copy-BundleForTest -Source $stageA -Destination (Join-Path $cases 'bad-manifest')
    Set-Content -LiteralPath (Join-Path $badManifest 'RELEASE-MANIFEST.json') -Value '{ not json' -Encoding UTF8
    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', $version, '-BundleDir', $badManifest, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'not valid JSON|SHA-256 mismatch') 'Corrupt manifest is rejected'

    $forbidden = Copy-BundleForTest -Source $stageA -Destination (Join-Path $cases 'forbidden')
    Set-Content -LiteralPath (Join-Path $forbidden 'venue-ca.key') -Value 'not a real key' -Encoding ASCII
    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', $version, '-BundleDir', $forbidden, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'forbidden files present') 'Forbidden .key file is rejected'

    $badZipDir = Join-Path $cases 'badzip'
    New-Item -ItemType Directory -Force -Path $badZipDir | Out-Null
    $badZip = Join-Path $badZipDir "$bundleName.zip"
    Copy-Item -LiteralPath $zipA -Destination $badZip -Force
    Set-Content -LiteralPath "$badZip.sha256" -Value ('0' * 64 + "  $bundleName.zip") -Encoding ASCII
    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', $version, '-ZipPath', $badZip, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'zip SHA-256 mismatch') 'Corrupt zip sidecar is rejected'

    $r = Invoke-Child -ScriptPath $verifyScript -Arguments @('-Version', '0.0.0', '-BundleDir', $stageA, '-RepoRoot', $script:repo)
    Assert-True ($r.ExitCode -ne 0 -and $r.Output -match 'does not match expected') 'Wrong expected version is rejected by verify-release'
}

# --- 5. Wrong version fails build before staging --------------------------
$wrong = Invoke-Child -ScriptPath $buildScript -Arguments @(
    '-Version', '9.9.9', '-OutputRoot', $outWrong, '-RepoRoot', $script:repo, '-AllowDirty')
$wrongStage = Join-Path $outWrong 'krida-v9.9.9-windows-x64'
Assert-True ($wrong.ExitCode -ne 0 -and $wrong.Output -match 'does not match requested') 'Wrong requested version fails the build'
Assert-True (-not (Test-Path -LiteralPath $wrongStage)) 'Failed version check stages nothing'

# --- Cleanup and summary ---------------------------------------------------
if ($KeepTemp) {
    Write-Line "temp_dir : $tempBase"
} else {
    Remove-Item -LiteralPath $tempBase -Recurse -Force -ErrorAction SilentlyContinue
}

if ($script:failures.Count -gt 0) {
    Write-Line "FAIL release script tests failed with $($script:failures.Count) failure(s) ($($script:passes) passed)"
    exit 1
}
Write-Line "PASS all release script tests passed ($($script:passes) checks)"
exit 0
