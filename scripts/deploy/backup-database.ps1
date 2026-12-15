#requires -Version 5.1
<#
.SYNOPSIS
    Backs up the KRIDA PostgreSQL database with pg_dump custom format.

.DESCRIPTION
    Two transport modes are supported:

    -DockerContainer <name>  runs pg_dump inside the container over its local
                             socket, copies the dump out with docker cp, and
                             removes the temporary file. No password is needed
                             for the standard PostgreSQL image local socket.
    -DatabaseUrl <url>       uses a native pg_dump.exe from PATH. Pass a URL
                             without a password and supply the password through
                             PGPASSWORD or a .pgpass file: a URL on the command
                             line is visible to other local processes.

    The output file is written atomically through a temporary path, receives a
    SHA-256 sidecar, and (on NTFS) has its ACL restricted to the current user,
    Administrators and SYSTEM because it contains audit entries, password
    hashes and agent credential digests. Pass -SkipAclHardening when writing to a
    destination whose access is controlled another way, such as a locked
    backup share.

.EXAMPLE
    powershell -File scripts\deploy\backup-database.ps1 `
      -DockerContainer krida-postgres -DockerUser krida -DockerDatabase krida `
      -Output D:\Backups\krida-2026-12-15.dump
#>
[CmdletBinding()]
param(
    [string]$DockerContainer,
    [string]$DockerUser = 'krida',
    [string]$DockerDatabase = 'krida',
    [string]$DatabaseUrl = $env:KRIDA_DATABASE_URL,
    [Parameter(Mandatory = $true)][string]$Output,
    [switch]$Force,
    [switch]$SkipAclHardening
)

$ErrorActionPreference = 'Stop'

if (-not $DockerContainer -and -not $DatabaseUrl) {
    throw 'Specify -DockerContainer or set KRIDA_DATABASE_URL / -DatabaseUrl'
}
if ($DockerContainer -and $PSBoundParameters.ContainsKey('DatabaseUrl')) {
    throw 'Specify either -DockerContainer or -DatabaseUrl, not both'
}
if ($DockerContainer -and $DockerDatabase -notmatch '^[A-Za-z_][A-Za-z0-9_]*$') {
    throw "DockerDatabase must be a plain PostgreSQL identifier, got '$DockerDatabase'"
}
if ((Test-Path -LiteralPath $Output) -and -not $Force) {
    throw "Output already exists: $Output (pass -Force to overwrite)"
}
$outDir = Split-Path -Parent $Output
if ($outDir -and -not (Test-Path -LiteralPath $outDir)) {
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
}
$partial = "$Output.partial-$([guid]::NewGuid().ToString('N'))"

try {
    if ($DockerContainer) {
        $docker = (Get-Command docker.exe -ErrorAction Stop).Source
        $remote = "/tmp/krida-backup-$([guid]::NewGuid().ToString('N')).dump"
        & $docker exec $DockerContainer pg_dump -U $DockerUser -d $DockerDatabase -Fc -f $remote
        if ($LASTEXITCODE -ne 0) { throw "pg_dump in container failed with exit $LASTEXITCODE" }
        try {
            & $docker cp "${DockerContainer}:$remote" $partial
            if ($LASTEXITCODE -ne 0) { throw "docker cp failed with exit $LASTEXITCODE" }
        } finally {
            & $docker exec $DockerContainer rm -f $remote 2>&1 | Out-Null
        }
    } else {
        $pgDump = (Get-Command pg_dump -ErrorAction Stop).Source
        & $pgDump "--dbname=$DatabaseUrl" --format=custom "--file=$partial"
        if ($LASTEXITCODE -ne 0) { throw "pg_dump failed with exit $LASTEXITCODE" }
    }

    $length = (Get-Item -LiteralPath $partial).Length
    if ($length -le 0) { throw 'pg_dump produced an empty file' }
    Move-Item -LiteralPath $partial -Destination $Output -Force

    if (-not $SkipAclHardening) {
        $icacls = Join-Path $env:SystemRoot 'System32\icacls.exe'
        $userSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $icaclsArgs = @(
            $Output,
            '/inheritance:r',
            '/grant:r',
            ("*{0}:(F)" -f $userSid),
            '*S-1-5-32-544:(F)',
            '*S-1-5-18:(F)',
            '/Q'
        )
        & $icacls @icaclsArgs | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "icacls failed to restrict $Output; pass -SkipAclHardening if the destination ACL is managed separately"
        }
    }

    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Output).Hash.ToLowerInvariant()
    $sidecar = "$Output.sha256"
    Set-Content -LiteralPath $sidecar -Value "$hash  $(Split-Path -Leaf $Output)" -Encoding Ascii
    Write-Output "backup : $Output"
    Write-Output "bytes  : $length"
    Write-Output "sha256 : $hash"
    if (-not $SkipAclHardening) {
        Write-Output 'acl    : unrestricted inheritance removed; current user, Administrators, SYSTEM full'
    }
} finally {
    if (Test-Path -LiteralPath $partial) {
        Remove-Item -LiteralPath $partial -Force -ErrorAction SilentlyContinue
    }
}
