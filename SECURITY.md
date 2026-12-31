# Security

## Report a security problem

Please do not post security problems as a public issue. Write to **support@offnetvault.com**, or open **Security** on this project's GitHub page and choose **Report a vulnerability**. Only the maintainer can see it.

Say what you did, what happened and which version you used. Leave out passwords, private files and personal paths. This is a small project, so a reply can take some days. Only the newest version gets fixes.

## What the app does

- It starts Offline. Downloads need your review and approval.
- It listens only on your own PC (127.0.0.1) and asks each window for its own key.
- It checks downloaded files against published checksums when they exist.
- It never runs a downloaded file by itself.
- Pages in your books cannot run scripts or contact websites on their own.

## What it cannot do

- It cannot promise that a file is safe. A checksum only shows that the file matches the published one.
- It is not signed yet, so neither Windows nor Linux can confirm who made it.
- It does not encrypt your library or settings. Anyone who can use your account on this PC can read them.

## Parts made by others

The book reader uses libzim, Xapian, Zstandard, liblzma, zlib and ICU. On December 29, 2026 they were compared with public lists of known security problems.

- Zstandard 1.5.7 has a known problem, [CVE-2026-124851](https://security-tracker.debian.org/tracker/CVE-2026-124851). A manipulated book file could show leftovers from the app's memory on a page. The app opens only the books on its own list and checks every download against its published checksum. Do not copy book files from other places into your library. The makers of the reader still used 1.5.7 on that day. The plan is to update once they include the fix.
- None of the problems listed for the other five was found to affect how the app uses them.
