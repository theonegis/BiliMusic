#!/bin/sh
set -eu

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    printf 'Usage: %s BINARY [PREFIX]\n' "$0" >&2
    exit 2
fi

case "$1" in
    /*) binary=$1 ;;
    *) binary="$PWD/$1" ;;
esac

if [ ! -f "$binary" ] || [ ! -x "$binary" ]; then
    printf 'Expected an executable BiliMusic binary at %s\n' "$binary" >&2
    exit 2
fi

if [ "$#" -eq 2 ]; then
    prefix=$2
else
    prefix="$HOME/.local"
fi
case "$prefix" in
    *'='*|*'
'*) printf 'The prefix cannot contain = or a newline.\n' >&2; exit 2 ;;
    /*) ;;
    *) printf 'PREFIX must be an absolute path.\n' >&2; exit 2 ;;
esac
prefix=${prefix%/}
data_dir="$prefix/share"
if [ "$#" -eq 1 ]; then
    case "${XDG_DATA_HOME:-}" in
        /*) data_dir=$XDG_DATA_HOME ;;
    esac
fi

destination=${DESTDIR:-}
packaging_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
binary_path="$prefix/bin/bilimusic-desktop"
desktop_dir="$destination$data_dir/applications"
theme_dir="$destination$data_dir/icons/hicolor"

install -d "$destination$prefix/bin" "$desktop_dir"
install -m 0755 "$binary" "$destination$binary_path"

# Encode the absolute executable path so launchers work without a configured PATH.
exec_path=$(printf '%s' "$binary_path" | sed -e 's/\\/\\\\\\\\/g' -e 's/["`$]/\\\\&/g' -e 's/%/%%/g')
BILIMUSIC_DESKTOP_EXEC=$exec_path awk '
    /^Exec=/ { print "Exec=\"" ENVIRON["BILIMUSIC_DESKTOP_EXEC"] "\""; next }
    { print }
' "$packaging_dir/BiliMusic.desktop" > "$desktop_dir/BiliMusic.desktop"
chmod 0644 "$desktop_dir/BiliMusic.desktop"

for icon_dir in "$packaging_dir"/hicolor/*/apps; do
    size=$(basename -- "$(dirname -- "$icon_dir")")
    install -d "$theme_dir/$size/apps"
    install -m 0644 "$icon_dir/BiliMusic.png" "$theme_dir/$size/apps/BiliMusic.png"
done
touch "$theme_dir"
