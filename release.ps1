# Build, check and stage one release in dist. Nothing is uploaded.
#   .\release.ps1          the real thing. Stops if the license or notices are not ready.
#   .\release.ps1 -Draft   the same files for private testing only.
param([switch]$Draft)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    $version = [regex]::Match((Get-Content -LiteralPath 'Cargo.toml' -Raw),'(?m)^version = "([^"]+)"').Groups[1].Value
    $name = "OffNet-Vault-$version-Windows-x64"
    $source = 'local\reader-source.zip'
    $warning = 'dist\DRAFT - DO NOT SHARE.txt'
    if (Get-ChildItem -Path "dist\$name*" -ErrorAction SilentlyContinue) {
        throw "dist already has files for $version. Move them away or choose a new version number."
    }
    if (-not $Draft) {
        if (-not (Test-Path -LiteralPath 'LICENSE')) { throw 'There is no LICENSE file yet. Use -Draft for a private test.' }
        if (Select-String -LiteralPath 'assets\THIRD-PARTY-NOTICES.txt' -SimpleMatch 'STILL MISSING FROM THIS LIST' -Quiet) {
            throw 'The third-party notices are not complete yet. Use -Draft for a private test.'
        }
        if (-not (Test-Path -LiteralPath $source)) { throw "Missing $source. See docs\BUILDING.md." }
        if (git status --porcelain) { throw 'Commit your changes first, so the release matches the source.' }
        if (Test-Path -LiteralPath $warning) { throw 'dist holds draft files. Move them away first.' }
    }
    New-Item -ItemType Directory -Force -Path 'dist','local' | Out-Null
    # Set aside the generated list from an earlier build of this version.
    if (Test-Path -LiteralPath "local\setup-$version.rs") {
        Move-Item -Force -LiteralPath "local\setup-$version.rs" -Destination "local\setup-$version.previous"
    }
    if ($Draft) { 'Test build. The license or notices are not final. Do not share these files.' | Set-Content -LiteralPath $warning -Encoding ascii }
    & .\build-windows.ps1
    & .\package-desktop.ps1 -SkipBuild
    & .\build-windows.ps1 -PrivateSetup
    # The reader is GPL software. Its matching source is published with every release.
    if (-not $Draft) { Copy-Item -LiteralPath $source -Destination "dist\OffNet-Vault-$version-reader-source.zip" }
    python tests/run_all.py --kit
    if ($LASTEXITCODE) { throw 'A check on the finished files failed. Do not share them.' }
    Write-Output "`nReady in dist:"
    Get-ChildItem -Path "dist\OffNet-Vault-$version-*" -File | ForEach-Object { Write-Output "  $($_.Name)  $($_.Length) bytes" }
    if ($Draft) { Write-Output 'DRAFT ONLY. Do not share.' }
} finally {
    Pop-Location
}
