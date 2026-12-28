# Build both Windows executables offline with stable names for source paths.
# Remap paths throughout. Only the two Windows front ends use the static CRT.
param([switch]$PrivateSetup)
$ErrorActionPreference = 'Stop'
$encoded = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $PSScriptRoot
try {
    if ($encoded -or $env:RUSTFLAGS) {
        throw 'Use a clean build shell without custom Rust flags for the Windows kit.'
    }
    $flags = @()
    foreach ($entry in @(
        @{ Root = $env:USERPROFILE; Alias = '/build/home' },
        @{ Root = $env:CARGO_HOME; Alias = '/build/cargo' },
        @{ Root = $PSScriptRoot; Alias = '/build/vault' }
    )) {
        if ($entry.Root) {
            $root = [IO.Path]::GetFullPath($entry.Root)
            $flags += "--remap-path-prefix=$root=$($entry.Alias)"
        }
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    # Keep the C++ service and its pinned reader on the matching shared
    # runtime. Setup and the launcher must start even if that runtime is absent.
    $frontEndFlags = ($flags + @('-C', 'target-feature=+crt-static')) -join [char]31
    if ($PrivateSetup) {
        $env:CARGO_ENCODED_RUSTFLAGS = $frontEndFlags
        python -I -B maintenance/windows_setup.py --prepare
        if ($LASTEXITCODE) { throw 'Setup input review failed' }
        cargo build --offline --release --locked --manifest-path desktop/Cargo.toml --features private-setup --bin vault-setup
        if ($LASTEXITCODE) { throw 'Setup build failed' }
        python -I -B maintenance/windows_setup.py --stage
        if ($LASTEXITCODE) { throw 'Setup checks failed' }
        return
    }
    cargo build --offline --release --locked
    if ($LASTEXITCODE) { throw 'Service build failed' }
    $env:CARGO_ENCODED_RUSTFLAGS = $frontEndFlags
    cargo build --offline --release --locked --manifest-path desktop/Cargo.toml
    if ($LASTEXITCODE) { throw 'Window build failed' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $encoded
    Pop-Location
}
