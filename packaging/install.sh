#!/bin/sh
# Add VillaWolf to this user's application menu. Only files in your home folder change.
# A release download already holds the finished program; in the source folder it is built first.
set -eu
cd "$(dirname "$0")/.."
if [ -f villawolf ]; then
    bin=villawolf
else
    cargo build --release
    bin="${CARGO_TARGET_DIR:-target}/release/villawolf"
fi
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "$bin" "$HOME/.local/bin/villawolf"
# The reader for Finale files, when it was built or came with the download.
if [ -f "$(dirname "$bin")/denigma" ]; then
    install -Dm755 "$(dirname "$bin")/denigma" "$HOME/.local/lib/villawolf/denigma"
fi
install -Dm644 packaging/villawolf.desktop "$data/applications/villawolf.desktop"
install -Dm644 packaging/villawolf.svg "$data/icons/hicolor/scalable/apps/villawolf.svg"
install -Dm644 packaging/villawolf-symbolic.svg "$data/icons/hicolor/symbolic/apps/villawolf-symbolic.svg"
install -Dm644 packaging/villawolf-mime.xml "$data/mime/packages/villawolf.xml"
if command -v update-mime-database >/dev/null; then update-mime-database "$data/mime" || true; fi
if command -v update-desktop-database >/dev/null; then update-desktop-database "$data/applications" || true; fi
echo "Installed. If the menu entry doesn't start, make sure $HOME/.local/bin is in your PATH."
