# Security

## Report a security problem

Please do not post security problems as a public issue. On this project's GitHub page, open **Security**, then **Report a vulnerability**. Only the maintainer can see it.

Say what you did, what happened and which version you used. Leave out passwords, private files and personal paths. This is a small project, so a reply can take some days. Only the newest version gets fixes.

## What the app does

- It starts Offline. Downloads need your review and approval.
- It listens only on your own PC (127.0.0.1) and asks each window for its own key.
- It checks downloaded files against published checksums when they exist.
- It never runs a downloaded file by itself.

## What it cannot do

- It cannot promise that a file is safe. A checksum only shows that the file matches the published one.
- It is not signed yet, so Windows cannot confirm who made it.
- It does not encrypt your library or settings. Anyone who can use your Windows account can read them.
