#!/bin/bash
# Build the book reader for Linux from local/reader-source.zip. No downloads.
#
# The ZIP holds the same source versions as the Windows reader. Everything is
# linked into the app, so Linux needs no reader files beside it.
# Usage: maintenance/linux_reader.sh [ZIP] [OUTPUT FOLDER]
set -euo pipefail
project=$(cd "$(dirname "$0")/.." && pwd)
zip=$(realpath "${1:-$project/local/reader-source.zip}")
out=$(realpath -m "${2:-$project/local/libzim-linux}")
jobs=${JOBS:-$(( $(nproc) > 12 ? 12 : $(nproc) ))}
work=$(mktemp -d "${TMPDIR:-/tmp}/vault-reader-XXXXXX")
trap 'rm -rf "$work"' EXIT
[ ! -e "$out" ] || { echo "$out already exists. Move it away first."; exit 1; }

python3 -I - "$zip" "$project/maintenance/reader_source.py" "$work" <<'PY'
# Take the list of parts and their checksums from the script that packs the ZIP.
import hashlib, runpy, sys, zipfile
from pathlib import Path
parts = runpy.run_path(sys.argv[2])['PARTS']
work = Path(sys.argv[3])
with zipfile.ZipFile(sys.argv[1]) as package:
    for title, name, sha, _ in parts:
        data = package.read('reader-source/' + name)
        if hashlib.sha256(data).hexdigest() != sha:
            raise SystemExit('Wrong checksum: ' + name)
        (work / name).write_bytes(data)
        print('Checked', title)
PY

cd "$work"
mkdir src build
for file in *.tar.gz *.tgz *.tar.xz; do tar -xf "$file" -C src; done
export CFLAGS="-O2 -fPIC -fstack-protector-strong -D_FORTIFY_SOURCE=2 -ffile-prefix-map=$work=."
export CXXFLAGS="$CFLAGS"
export SOURCE_DATE_EPOCH=315532800
export PKG_CONFIG_LIBDIR="$out/lib/pkgconfig"
log() { "$@" >> "$work/log.txt" 2>&1 || { tail -40 "$work/log.txt"; echo "Stopped at: $*"; exit 1; }; }
mkdir -p "$out/lib/pkgconfig" "$out/include"

zlib() { cd "$work/src/zlib-1.3.1"; log ./configure --static --prefix="$out"; log make -j"$jobs" install; }
lzma() {
  cd "$work/src/xz-5.2.11"
  log ./configure --prefix="$out" --libdir="$out/lib" --disable-shared --disable-xz --disable-xzdec \
    --disable-lzmadec --disable-lzmainfo --disable-lzma-links --disable-scripts --disable-doc --disable-nls
  log make -j"$jobs" install
}
zstd() {
  cd "$work/src/zstd-1.5.7"
  log patch -p1 -i "$(echo "$work"/src/kiwix-build-*/kiwixbuild/patches/zstd_qsort.patch)"
  log make -C lib -j"$jobs" PREFIX="$out" LIBDIR="$out/lib" install-static install-includes install-pc
}
icu() {
  cd "$work/src/icu/source"
  log ./configure --prefix="$out" --libdir="$out/lib" --enable-static --disable-shared --with-data-packaging=static \
    --disable-samples --disable-tests --disable-extras --disable-icuio --disable-layoutex --disable-dyload
  log make -j"$jobs" install
}
# These four do not depend on each other.
zlib & a=$!; lzma & b=$!; zstd & c=$!; icu & d=$!
for job in $a $b $c $d; do wait "$job"; done

# The same choices as in the Windows build of Kiwix.
cd "$work"/src/xapian-meson-*/xapian-core
# Meson before 1.1 only knows the old name of the options file.
[ -e meson_options.txt ] || cp meson.options meson_options.txt
# Take unique numbers from Linux itself, as Xapian's own setup can do, instead
# of from one more library. Leave out Xapian's tests.
sed -i -e "s/^    uuid_dep = dependency('uuid')\$/    cdata.set('USE_PROC_FOR_UUID', 1)\n    uuid_dep = dependency('', required: false)/" \
  -e "s/^  subdir('tests')\$/  # no tests/" meson.build
grep -q USE_PROC_FOR_UUID meson.build && ! grep -q "^  subdir('tests')" meson.build
log meson setup "$work/build/xapian" --prefix="$out" --libdir=lib --buildtype=release -Ddefault_library=static \
  -Denable-sse=false -Denable-backend-chert=false -Denable-backend-remote=false
log ninja -C "$work/build/xapian" -j"$jobs" install

# Read with normal file access, like on Windows. With mapped files, a drive
# that is unplugged while reading would stop the whole app.
cd "$work/src/libzim-9.8.2"
log meson setup "$work/build/libzim" --prefix="$out" --libdir=lib --buildtype=release -Ddefault_library=static \
  -Dstatic-linkage=true -DUSE_MMAP=false -Dwithout_writer=true -Dexamples=false -Dtests=false -Dwerror=false
log ninja -C "$work/build/libzim" -j"$jobs" install

rm -rf "$out/bin" "$out/sbin" "$out/share" "$out/lib/icu"
ls -l "$out"/lib/*.a
