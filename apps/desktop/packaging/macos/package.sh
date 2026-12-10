#!/bin/sh
set -eu

if [ "$#" -ne 2 ]; then
    printf '用法：%s <已编译的桌面程序> <输出路径/BiliMusic.app>\n' "$0" >&2
    exit 2
fi

binary=$1
destination=$2
if [ ! -f "$binary" ] || [ ! -x "$binary" ]; then
    printf '找不到可执行文件：%s\n' "$binary" >&2
    exit 2
fi
case "$destination" in
    *.app) ;;
    *) printf '输出路径应以 .app 结尾。\n' >&2; exit 2 ;;
esac
if [ -e "$destination" ] || [ -L "$destination" ]; then
    printf '输出位置已有文件：%s\n' "$destination" >&2
    exit 2
fi

packaging_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
icon="$packaging_dir/../../../../assets/branding/bilimusic-icon.png"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/bilimusic-package.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 1' HUP INT TERM
bundle="$scratch/BiliMusic.app"
iconset="$scratch/BiliMusic.iconset"

mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$iconset"
install -m 755 "$binary" "$bundle/Contents/MacOS/BiliMusic"
install -m 644 "$packaging_dir/Info.plist" "$bundle/Contents/Info.plist"
install -m 644 "$packaging_dir/../../../../LICENSE" "$bundle/Contents/Resources/LICENSE.txt"
install -m 644 "$packaging_dir/../licenses/VIDEO-LICENSES.txt" "$bundle/Contents/Resources/VIDEO-LICENSES.txt"
install -m 644 "$packaging_dir/../licenses/MEDIA-CONTROLS-LICENSE.txt" "$bundle/Contents/Resources/MEDIA-CONTROLS-LICENSE.txt"
install -m 644 "$packaging_dir/../../../mobile/assets/licenses/LYRIC-CONVERSION-LICENSES.txt" "$bundle/Contents/Resources/LYRIC-CONVERSION-LICENSES.txt"
mkdir -p "$bundle/Contents/Resources/licenses/xattr"
for notice in LICENSE-APACHE LICENSE-MIT; do
    install -m 644 "$packaging_dir/../../../../crates/vendor/xattr/$notice" "$bundle/Contents/Resources/licenses/xattr/$notice"
done

for points in 16 32 128 256 512; do
    pixels=$((points * 2))
    sips -z "$points" "$points" "$icon" --out "$iconset/icon_${points}x${points}.png" >/dev/null
    sips -z "$pixels" "$pixels" "$icon" --out "$iconset/icon_${points}x${points}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$bundle/Contents/Resources/BiliMusic.icns"

plutil -lint "$bundle/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$bundle"
codesign --verify --strict "$bundle"

mkdir -p -- "$(dirname -- "$destination")"
ditto "$bundle" "$destination"
printf '%s\n' "$destination"
