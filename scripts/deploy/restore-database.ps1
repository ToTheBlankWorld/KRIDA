#requires -Version 5.1
<#
.SYNOPSIS
    Restores a KRIDA PostgreSQL backup produced by backup-database.ps1.

.DESCRIPTION
    Verifies the SHA-256 sidecar when present, checks the archive magic, then
    runs pg_restore in custom format with --no-owner --no-privileges
    --exit-on-error. In Docker mode the dump is copied into the container and
    removed afterwards.

    -RecreateDatabase drops and recreates the target database first. Without it
    the target database must already exist and be empty: a normal pg_restore
    into a database that already contains the schema fails, which is preferable
    to silently merging two histories. -Clean runs pg_restore --clean
    --if-exists instead, for an in-place restore into the existing database.

    Stop the KRIDA server service before restoring: it applies migrations at
    startup and may hold connections during the restore. Restore with a role
    that may create the schema objects, and keep the server stopped until the
    restore has finished.

.EXAMPLE
    powershell -File scripts\deploy\restore-database.ps1 `
      -DockerContainer krida-postgres -DockerUser krida -DockerDatabase krida `
      -Input D:\Backups\krida-2026-12-15.dump -RecreateDatabase
#>
[CmdletBinding()]
param(
    [Alias('Input')][Parameter(Mandatory = $true)][string]$BackupFile,
    [string]$DockerContainer,
    [string]$DockerUser = 'krida',
    [string]$DockerDatabase = 'krida',
    [string]$DatabaseUrl = $env:KRIDA_DATABASE_URL,
    [switch]$RecreateDatabase,
    [switch]$Clean
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $BackupFile)) {
    throw "Backup file not found: $BackupFile"
}
if (-not $DockerContainer -and -not $DatabaseUrl) {
    throw 'Specify -DockerContainer or set KRIDA_DATABASE_URL / -DatabaseUrl'
}
if ($DockerContainer -and $PSBoundParameters.ContainsKey('DatabaseUrl')) {
    throw 'Specify either -DockerContainer or -DatabaseUrl, not both'
}
if ($RecreateDatabase -and $Clean) {
    throw 'Specify either -RecreateDatabase or -Clean, not both'
}
if ($DockerContainer -and $DockerDatabase -notmatch '^[A-Za-z_][A-Za-z0-9_]*$') {
    throw "DockerDatabase must be a plain PostgreSQL identifier, got '$DockerDatabase'"
}

$sidecar = "$BackupFile.sha256"
if (Test-Path -LiteralPath $sidecar) {
    $expected = ((Get-Content -LiteralPath $sidecar -TotalCount 1) -split '\s+')[0].ToLowerInvariant()
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $BackupFile).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "Backup SHA-256 mismatch: expected $expected, got $actual"
    }
    Write-Output "verified sha256 : $actual"
} else {
    Write-Output 'warning : no SHA-256 sidecar beside the backup; restoring without an integrity check'
}

# pg_dump custom format starts with the ASCII bytes "PGDMP".
$stream = [System.IO.File]::OpenRead((Resolve-Path -LiteralPath $BackupFile).Path)
try {
    $magic = New-Object byte[] 5
    $read = $stream.Read($magic, 0, 5)
} finally {
    $stream.Dispose()
}
if ($read -ne 5 -or [System.Text.Encoding]::ASCII.GetString($magic) -ne 'PGDMP') {
    throw "Not a PostgreSQL custom-format archive: $BackupFile"
}

if ($DockerContainer) {
    $docker = (Get-Command docker.exe -ErrorAction Stop).Source
    $remote = "/tmp/krida-restore-$([guid]::NewGuid().ToString('N')).dump"
    & $docker cp $BackupFile "${DockerContainer}:$remote"
    if ($LASTEXITCODE -ne 0) { throw "docker cp failed with exit $LASTEXITCODE" }
    try {
        if ($RecreateDatabase) {
            & $docker exec $DockerContainer dropdb -U $DockerUser --if-exists --force $DockerDatabase
            if ($LASTEXITCODE -ne 0) { throw "dropdb failed with exit $LASTEXITCODE" }
            & $docker exec $DockerContainer createdb -U $DockerUser $DockerDatabase
            if ($LASTEXITCODE -ne 0) { throw "createdb failed with exit $LASTEXITCODE" }
        }
        $arguments = @('exec', $DockerContainer, 'pg_restore', '-U', $DockerUser, '-d', $DockerDatabase,
            '--no-owner', '--no-privileges', '--exit-on-error')
        if ($Clean) { $arguments += '--clean'; $arguments += '--if-exists' }
        $arguments += $remote
        & $docker @arguments
        if ($LASTEXITCODE -ne 0) { throw "pg_restore in container failed with exit $LASTEXITCODE" }
    } finally {
        & $docker exec $DockerContainer rm -f $remote 2>&1 | Out-Null
    }
} else {
    if ($RecreateDatabase) {
        $parsed = [regex]::Match($DatabaseUrl,
            '^(?<prefix>postgres(?:ql)?://(?:[^@/]*@)?[^/?]+)(?:/(?<db>[^?]*))?(?<query>\?.*)?$')
        if (-not $parsed.Success) { throw 'Cannot parse DatabaseUrl to locate the target database' }
        $dbName = $parsed.Groups['db'].Value
        if ($dbName -notmatch '^[A-Za-z_][A-Za-z0-9_]*$') {
            throw "Database name in DatabaseUrl must be a plain PostgreSQL identifier, got '$dbName'"
        }
        $maintenanceUrl = $parsed.Groups['prefix'].Value + '/postgres' + $parsed.Groups['query'].Value
        $psql = (Get-Command psql -ErrorAction Stop).Source
        & $psql "--dbname=$maintenanceUrl" -v ON_ERROR_STOP=1 `
            -c "DROP DATABASE IF EXISTS `"$dbName`" WITH (FORCE)" `
            -c "CREATE DATABASE `"$dbName`""
        if ($LASTEXITCODE -ne 0) { throw "psql drop/create failed with exit $LASTEXITCODE" }
    }
    $pgRestore = (Get-Command pg_restore -ErrorAction Stop).Source
    $restoreArguments = @("--dbname=$DatabaseUrl", '--no-owner', '--no-privileges', '--exit-on-error')
    if ($Clean) { $restoreArguments += '--clean'; $restoreArguments += '--if-exists' }
    $restoreArguments += $BackupFile
    & $pgRestore @restoreArguments
    if ($LASTEXITCODE -ne 0) { throw "pg_restore failed with exit $LASTEXITCODE" }
}
Write-Output "restored : $BackupFile -> target database"
