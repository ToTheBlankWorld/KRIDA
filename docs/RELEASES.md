# KRIDA Releases

This index lists published release artefacts, their checksums and the release notes. The release process
and versioning rules are in [VERSIONING.md](VERSIONING.md); installation instructions are in
[INSTALLATION.md](INSTALLATION.md).

Release zips and checksum sidecars are attached to Git tags / GitHub Releases. They are **not** committed
to the repository (the build output directory `/dist/` is ignored). Always verify a release zip against its
`.sha256` sidecar and run the bundled `scripts/release/verify-release.ps1` before installing.

| Version | Date | Tag | Release notes | Server bundle | Agent package |
| --- | --- | --- | --- | --- | --- |
| 1.0.0 | 2026-12-15 | `v1.0.0` | [v1.0.0](releases/v1.0.0.md) | `krida-v1.0.0-windows-x64.zip` + `.sha256` | Not built for v1.0.0 in this release (WiX 3.14.1 was unavailable on the release host). Build from the extracted bundle with `scripts/package/build-agent-msi.ps1 -Version 1.0.0`; unsigned |

## Release artefact naming

| Artefact | Name | Notes |
| --- | --- | --- |
| Release bundle directory | `krida-v<version>-windows-x64/` | Extracted tree with `bin/`, `web/`, `config/`, `scripts/`, `deploy/`, `docs/`, `README.md`, `SECURITY.md`, `LICENSE`, `RELEASE-MANIFEST.json`, `SHA256SUMS.txt` |
| Release zip | `krida-v<version>-windows-x64.zip` | Deterministic zip built by `scripts/release/build-release.ps1` from a clean committed tree |
| Zip checksum | `krida-v<version>-windows-x64.zip.sha256` | Line format `<64-hex-lowercase-sha256>  <zip filename>` |
| Bundle manifest | `RELEASE-MANIFEST.json` | Product, version, tag, protocol version, target, git commit, source date epoch, dirty flag |
| Per-file checksums | `SHA256SUMS.txt` | SHA-256 of every bundle file except itself, sorted by path |
| Agent MSI | `KridaAgent-<version>-x64.msi` | Not included in the release bundle or built for v1.0.0 (WiX 3.14.1 was unavailable on the release host). Build separately from the extracted bundle with `scripts/package/build-agent-msi.ps1` when WiX 3.14.1 is installed; sidecar `.msi.sha256`; unsigned |
| Release notes | `docs/releases/v<version>.md` | Not included inside the bundle (avoids a checksum circularity); published with the tag |

## Verification (from the repository or an extracted bundle)

```powershell
$zip = 'C:\Deploy\krida-v1.0.0-windows-x64.zip'
$line = Get-Content "$zip.sha256" -TotalCount 1
$expected = ($line -split '\s+')[0].ToLowerInvariant()
$actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
if ($actual -ne $expected) { throw 'Release zip SHA-256 mismatch' }
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release\verify-release.ps1 `
  -ZipPath $zip -Version 1.0.0
```

When verifying an extracted bundle, point `-BundleDir` at the extracted directory (the verifier checks
`RELEASE-MANIFEST.json`, `SHA256SUMS.txt`, required files and absence of forbidden files/private-key
markers).
