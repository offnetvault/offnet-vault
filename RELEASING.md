# How to publish a version

Follow these steps each time. Everything up to step 5 stays on your PC. Allow about 15 minutes.

## 1. Choose the number

Small fixes: raise the last number, for example 0.50.1 to 0.50.2. Never reuse a number.

Change it in these places:

- `Cargo.toml` and `desktop/Cargo.toml`, the `version` line
- `frontend/releases.js`, a new first line in the list with a short title and one or two sentences
- `CHANGELOG.md`, a new section at the top
- `desktop/START HERE.txt` and `QUICKSTART.txt`, the first lines

Then let the tests and lock files pick it up:

```powershell
python maintenance/set_version.py
```

It updates the lock files and test numbers, and tells you if a place above still has the old number.

## 2. Test

```powershell
.\build-windows.ps1
python tests/run_all.py
```

The last line must say that everything passed. If not, stop and fix it first.

## 3. Commit and build the files

```powershell
git add -A
git commit -m "Release 0.50.1"
.\release.ps1
```

`release.ps1` stops if the license is missing, if license notices are incomplete, or if any check fails. When it finishes, `dist` holds five files for the version: the ZIP, the Setup file, a `.sha256` file for each and the reader source ZIP.

Then make the Linux files from the same commit on Ubuntu 22.04, for example in WSL. [Build it yourself](docs/BUILDING.md#on-linux) says how to set that up.

```sh
./release-linux.sh
```

Copy the four new files from its `dist` folder into this one: the `.tar.gz` and `.deb` files and a `.sha256` file for each. That makes nine.

## 4. Try it like a friend

1. Extract the new ZIP into an empty folder and create a test library. Check that it starts empty and Offline.
2. Check that an update keeps settings. Use the previous ZIP and the new one:

```powershell
python -I -B tests/update.py dist\OLD.zip dist\NEW.zip
```

3. Check that the new Setup file can copy settings from the previous one. This installs and removes test copies in a temporary folder:

```powershell
python -I -B tests/setup_clicks.py --kit --older dist\OLD-Setup.exe
```

## 5. Publish on GitHub

This is the public step.

1. Send the commits to GitHub. The first time, GitHub asks you to sign in and to allow it:

```powershell
git push
```

2. On the project page, choose **Releases**, then **Draft a new release**.
3. Choose **Select tag**, type `v0.50.1` and choose **Create new tag**. Use the same text as the title.
4. Paste the new section from `CHANGELOG.md`.
5. Drag in all nine files for this version from `dist`. The reader source ZIP must be there every time, because its license asks for it. Count them before you go on. GitHub locks a release once it is published, so no file can be added, changed or removed after that.
6. Tick **Set as a pre-release** if you want only a few friends to try it first.
7. Choose **Publish release**.

## 6. Check it

Open the release page in a private browser window. Download the ZIP, compare its SHA-256 and start it once. If you have a Linux PC or a virtual machine, do the same with the `.deb` file.

## If something is wrong

Fix the problem and publish the next number. You can still edit the text of a published release, for example to put a warning in the first line. If a version is harmful, delete its whole release. Its number cannot be used again.

Never commit passwords, tokens, the `local` folder or anything from `App\State`.
