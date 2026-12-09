#!/bin/sh
set -eu

if [ "$#" -ne 2 ]; then
    printf 'Usage: %s DESKTOP_BINARY OUTPUT.dmg\n' "$0" >&2
    exit 2
fi

packaging_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
scratch=$(mktemp -d "${TMPDIR:-/tmp}/bilimusic-dmg.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$scratch/volume" "$(dirname -- "$2")"
sh "$packaging_dir/package.sh" "$1" "$scratch/volume/BiliMusic.app"
ln -s /Applications "$scratch/volume/Applications"
hdiutil create -volname BiliMusic -srcfolder "$scratch/volume" -fs HFS+ -format UDZO "$2"
hdiutil verify "$2"
