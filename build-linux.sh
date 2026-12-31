#!/bin/sh
# Build the service and its window offline, with stable names for source paths.
# To share the result, build on Ubuntu 22.04. Programs built on a newer system
# only start on systems that are as new. See docs/BUILDING.md.
set -eu
cd "$(dirname "$0")"
if [ -n "${RUSTFLAGS-}${CARGO_ENCODED_RUSTFLAGS-}${CFLAGS-}${CXXFLAGS-}" ]; then
    echo 'Use a clean shell without custom compiler flags.' >&2
    exit 1
fi
rust='' c=''
for pair in "$HOME=/build/home" "${CARGO_HOME:-$HOME/.cargo}=/build/cargo" "$(pwd -P)=/build/vault"; do
    rust="$rust$(printf '\037')--remap-path-prefix=$pair"
    c="$c '-ffile-prefix-map=$pair'"
done
# The window knows the checksum of the finished service. So the names of
# functions are left out here, and nothing changes the finished files later.
export CARGO_ENCODED_RUSTFLAGS="${rust#?}" CARGO_PROFILE_RELEASE_STRIP=symbols
export CFLAGS="$c" CXXFLAGS="$c" CC_SHELL_ESCAPED_FLAGS=1
cargo build --offline --locked --release
cargo build --offline --locked --release --manifest-path desktop/Cargo.toml
