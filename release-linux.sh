#!/bin/sh
# Build, pack and check the Linux files of one release in dist. Nothing is uploaded.
# Run it on Ubuntu 22.04, after the change to the version is committed.
set -eu
cd "$(dirname "$0")"
./build-linux.sh
python3 -I -B maintenance/linux_package.py
python3 -I -B tests/run_all.py --kit
