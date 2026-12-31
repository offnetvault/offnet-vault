#!/bin/sh
# Add OffNet Vault to the app menu of your account. No administrator rights.
#
#   ./add-to-menu.sh            add it, or correct it after moving this folder
#   ./add-to-menu.sh --remove   take it out again. Vault and your library stay.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$data/applications/offnet-vault.desktop
icon=$data/icons/hicolor/scalable/apps/offnet-vault.svg

if [ "$(id -u)" = 0 ]; then
  echo "Run this as a normal user, without sudo."
  exit 1
fi
case ${1:-} in
  --remove)
    rm -f "$entry" "$icon"
    echo "OffNet Vault is no longer in the app menu. The program and your library are still there."
    ;;
  "")
    [ -x "$here/offnet-vault" ] || { echo "Keep this file beside offnet-vault."; exit 1; }
    case $here in
      *%* | *[[:cntrl:]]*)
        echo "App menus cannot start a program from a folder with a % sign in its name. Rename the folder and try again."
        exit 1
        ;;
    esac
    # A path in quotes needs some signs marked, and the menu file marks each
    # backslash once more.
    program=$(printf %s "$here/offnet-vault" | sed -e 's/[\\"`$]/\\&/g' -e 's/\\/\\\\/g')
    mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
    cp "$here/App/offnet-vault.svg" "$icon"
    # The menu looks for new icons only when this folder is newer than its list.
    touch "$data/icons/hicolor"
    # awk reads the path from the environment, so its backslashes stay as they are.
    PROGRAM=$program awk '
      /^Exec=/ { sub(/^Exec=offnet-vault/, ""); print "Exec=\"" ENVIRON["PROGRAM"] "\"" $0; next }
      { print }' "$here/App/offnet-vault.desktop" > "$entry"
    echo "OffNet Vault is in your app menu now. If it does not show up, sign out and in again."
    ;;
  *)
    echo "Use ./add-to-menu.sh or ./add-to-menu.sh --remove"
    exit 1
    ;;
esac
