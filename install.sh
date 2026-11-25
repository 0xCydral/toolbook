#!/bin/sh
# Install the release build of toolbook into a user-owned directory.
set -eu
umask 022

here=$(CDPATH= cd "$(dirname "$0")" && pwd)
bin="$here/target/release/toolbook"

if [ -n "${TOOLBOOK_INSTALL_DIR:-}" ]; then
    dest=$TOOLBOOK_INSTALL_DIR
elif [ -n "${HOME:-}" ]; then
    dest="$HOME/.local/bin"
else
    echo "install: set HOME or TOOLBOOK_INSTALL_DIR" >&2
    exit 1
fi

case "$dest" in
    /*) ;;
    *)
        echo "install: TOOLBOOK_INSTALL_DIR must be an absolute path" >&2
        exit 1
        ;;
esac

if [ ! -f "$bin" ] || [ ! -x "$bin" ]; then
    echo "install: $bin is missing; run cargo build --release first" >&2
    exit 1
fi

if [ -d "$dest/toolbook" ]; then
    echo "install: $dest/toolbook is a directory" >&2
    exit 1
fi

mkdir -p "$dest"
tmp="$dest/.toolbook.tmp.$$"
trap 'rm -f "$tmp"' 0 HUP INT TERM
cp "$bin" "$tmp"
chmod 755 "$tmp"
mv -f "$tmp" "$dest/toolbook"
trap - 0 HUP INT TERM

echo "installed $dest/toolbook"
