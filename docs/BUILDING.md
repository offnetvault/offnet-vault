# Build it yourself

You need Windows 10 or 11 x64, Rust (stable, MSVC), the Visual Studio C++ build tools with the Windows SDK, Python 3.11 or newer and Node.js. The interface tests also use Google Chrome.

## Get the reader files once

The book reader uses six ready-made files that are not stored in this repository.

1. Download the wheel named in [native/RUNTIME.txt](../native/RUNTIME.txt) and check its SHA-256 against the value there.
2. A wheel is a ZIP file. Find `zim-9.dll` and the five `icu*74.dll` files inside.
3. Copy the six files into `local\libzim`. The build stops if any of them differs from [native/runtime.sha256](../native/runtime.sha256).

## Keep the reader source with each release

The book reader is GPL software, so every release also carries its matching source code. Keep one ZIP named `local\reader-source.zip` with the source archives for libzim 9.8.2 and Xapian 1.4.23, the build scripts used for that libzim release and the license files of its other parts. `release.ps1` copies it next to the download and stops if it is missing. It only changes when the reader files change.

## Build and test

Run these in PowerShell in the project folder. The first line fetches the Rust packages listed in the lock files.

```powershell
cargo fetch --locked; cargo fetch --locked --manifest-path desktop/Cargo.toml
.\build-windows.ps1
python tests/run_all.py
```

If PowerShell refuses to run a script, start it with `powershell -ExecutionPolicy Bypass -File .\build-windows.ps1`. That applies to this one run only.

To make a private test package, run `.\release.ps1 -Draft`. See [RELEASING.md](../RELEASING.md) for real releases.

## Where things are

| Folder | Contents |
| --- | --- |
| `src` | The local service, in Rust |
| `desktop` | The Windows app and Setup |
| `frontend` | The screens, in plain HTML, CSS and JavaScript |
| `native` | The C++ link to the book reader |
| `assets` | The catalog, guide and license texts |
| `tests`, `maintenance` | Checks and release tools |
