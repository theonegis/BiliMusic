#!/bin/sh
set -eu

if [ "$#" -lt 5 ] || [ "$#" -gt 6 ]; then
    printf 'Usage: %s BUILD_TOOLS INPUT.apk OUTPUT.apk KEYSTORE PASSWORD_FILE [KEY_ALIAS]\n' "$0" >&2
    exit 2
fi

tools=$1
input=$2
output=$3
keystore=$4
password_file=$5
case "$input" in
    /*) ;;
    *) input="$PWD/$input" ;;
esac
case "$output" in
    *.apk) ;;
    *) printf 'Expected an APK output path\n' >&2; exit 2 ;;
esac
if [ -e "$output" ] || [ -L "$output" ]; then
    printf 'Output already exists: %s\n' "$output" >&2
    exit 2
fi

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
license="$script_dir/../../../LICENSE"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/bilimusic-apk.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 1' HUP INT TERM

cp "$input" "$scratch/payload.apk"
mkdir -p "$scratch/assets"
cp "$license" "$scratch/assets/bilimusic-license.txt"
(cd "$scratch" && zip -q -X payload.apk assets/bilimusic-license.txt)
"$tools/zipalign" -P 16 -f 4 "$scratch/payload.apk" "$scratch/aligned.apk"
"$tools/apksigner" sign --ks "$keystore" --ks-key-alias "${6:-bilimusic-release}" \
    --ks-pass "file:$password_file" --out "$scratch/signed.apk" "$scratch/aligned.apk"
"$tools/apksigner" verify --print-certs "$scratch/signed.apk"
"$tools/zipalign" -c -P 16 4 "$scratch/signed.apk"
unzip -p "$scratch/signed.apk" assets/bilimusic-license.txt | cmp "$license" -
mkdir -p "$(dirname -- "$output")"
cp "$scratch/signed.apk" "$output"
