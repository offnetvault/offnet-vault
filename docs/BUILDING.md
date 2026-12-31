# Build it yourself

This page starts with Windows. [Linux](#on-linux) is further down.

You need Windows 10 or 11 x64, Rust (stable, MSVC), the Visual Studio C++ build tools with the Windows SDK, Python 3.11 or newer and Node.js. The interface tests also use Google Chrome.

## Get the reader files once

The book reader uses six ready-made files that are not stored in this repository.

1. Download the wheel named in [native/RUNTIME.txt](../native/RUNTIME.txt) and check its SHA-256 against the value there.
2. A wheel is a ZIP file. Find `zim-9.dll` and the five `icu*74.dll` files inside.
3. Copy the six files into `local\libzim`. The build stops if any of them differs from [native/runtime.sha256](../native/runtime.sha256).

## Keep the reader source with each release

The book reader is GPL software, so every release also carries its source code. Windows and Linux use the same source versions. [reader_source.py](../maintenance/reader_source.py) lists the exact files, addresses and checksums. Save them under `local\downloads`, then pack them:

```powershell
python maintenance/reader_source.py
```

This makes `local\reader-source.zip`. `release.ps1` copies it next to the download and stops if it is missing. You only need to repeat this when the reader files change.

## Build and test

Run these in PowerShell in the project folder. The first line fetches the Rust packages listed in the lock files.

```powershell
cargo fetch --locked; cargo fetch --locked --manifest-path desktop/Cargo.toml
.\build-windows.ps1
python tests/run_all.py
```

If PowerShell refuses to run a script, start it with `powershell -ExecutionPolicy Bypass -File .\build-windows.ps1`. That applies to this one run only.

To make a private test package, run `.\release.ps1 -Draft`. See [RELEASING.md](../RELEASING.md) for real releases.

## On Linux

Use Ubuntu 22.04 for files that you want to share. A program built on a newer system only starts on systems that are as new. A virtual machine or WSL is fine. You need Rust (stable) and these packages:

```sh
sudo apt install build-essential pkg-config meson ninja-build patch xz-utils openssl python3 libwebkit2gtk-4.1-0 xvfb dbus
```

Build the book reader once. Save the files that [reader_source.py](../maintenance/reader_source.py) lists under `local/downloads`, then:

```sh
python3 maintenance/reader_source.py
maintenance/linux_reader.sh
```

This makes `local/libzim-linux`. Everything in it becomes part of the program. After that, build and test as a normal user:

```sh
cargo fetch --locked; cargo fetch --locked --manifest-path desktop/Cargo.toml
./build-linux.sh
python3 tests/run_all.py
```

The window tests use invisible screens, so nothing shows up. If your `/tmp` folder is only kept in memory, set `TMPDIR` to a folder on a drive first, because Vault refuses such folders for a library.

`./release-linux.sh` builds, packs and checks both Linux downloads in `dist`.

## Where things are

| Folder | Contents |
| --- | --- |
| `src` | The local service, in Rust |
| `desktop` | The window for Windows and Linux, and the Windows Setup |
| `frontend` | The screens, in plain HTML, CSS and JavaScript |
| `native` | The C++ link to the book reader |
| `assets` | The catalog, guide and license texts |
| `tests`, `maintenance` | Checks and release tools |
