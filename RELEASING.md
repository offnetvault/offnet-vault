# How to publish a version

Follow these steps each time. Everything up to step 5 stays on your PC. Allow about 15 minutes.

## 1. Choose the number

Small fixes: raise the last number, for example 0.46.30 to 0.46.31. Never reuse a number.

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
git commit -m "Release 0.46.30"
.\release.ps1
```

`release.ps1` stops if the license is missing, if license notices are incomplete, or if any check fails. When it finishes, `dist` holds five files for the version: the ZIP, the Setup file, a `.sha256` file for each and the reader source ZIP.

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

1. Open GitHub Desktop and choose **Push origin**.
2. On the project page, choose **Releases**, then **Draft a new release**.
3. Choose **Select tag**, type `v0.46.30` and choose **Create new tag**. Use the same text as the title.
4. Paste the new section from `CHANGELOG.md`.
5. Drag in all five files for this version from `dist`. The reader source ZIP must be there every time, because its license asks for it.
6. Tick **Set as a pre-release** if you want only a few friends to try it first.
7. Choose **Publish release**.

## 6. Check it

Open the release page in a private browser window. Download the ZIP, compare its SHA-256 and start it once.

## If something is wrong

Do not replace files in a published release. Fix the problem and publish the next number. If a version is harmful, edit its release, put a warning in the first line and delete the files.

Never commit passwords, tokens, the `local` folder or anything from `App\State`.
