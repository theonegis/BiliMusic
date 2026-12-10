#!/bin/sh
set -eu

if [ "$#" -ne 3 ]; then
    printf 'Usage: %s BINARY VERSION OUTPUT_DIRECTORY\n' "$0" >&2
    exit 2
fi

binary=$1
version=$2
case "$version" in
    ''|*[!0-9.]*) printf 'Invalid version: %s\n' "$version" >&2; exit 2 ;;
esac
mkdir -p "$3"
out=$(CDPATH='' cd -- "$3" && pwd)
packaging_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
license="$packaging_dir/../../../../LICENSE"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/bilimusic-linux.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 1' HUP INT TERM

root="$scratch/staging"
DESTDIR="$root" sh "$packaging_dir/install.sh" "$binary" /usr
install -D -m 0644 "$license" "$root/usr/share/doc/bilimusic/copyright"
install -m 0644 "$packaging_dir/../licenses/VIDEO-LICENSES.txt" "$root/usr/share/doc/bilimusic/VIDEO-LICENSES.txt"
install -m 0644 "$packaging_dir/../licenses/MEDIA-CONTROLS-LICENSE.txt" "$root/usr/share/doc/bilimusic/MEDIA-CONTROLS-LICENSE.txt"
install -m 0644 "$packaging_dir/../../../mobile/assets/licenses/LYRIC-CONVERSION-LICENSES.txt" "$root/usr/share/doc/bilimusic/LYRIC-CONVERSION-LICENSES.txt"
for notice in LICENSE-APACHE LICENSE-MIT; do
    install -m 0644 "$packaging_dir/../../../../crates/vendor/xattr/$notice" "$root/usr/share/doc/bilimusic/xattr-$notice"
done

rpm_root="$scratch/rpm"
mkdir -p "$rpm_root"/BUILD "$rpm_root"/BUILDROOT "$rpm_root"/RPMS "$rpm_root"/SOURCES "$rpm_root"/SPECS "$rpm_root"/SRPMS
rpmbuild -bb --define "_topdir $rpm_root" --define "release_version $version" \
    --define "staged_tree $root" "$packaging_dir/bilimusic.spec"
install -m 0644 "$rpm_root/RPMS/x86_64/bilimusic-$version-1.x86_64.rpm" "$out/bilimusic_${version}_linux_x86_64.rpm"

mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: bilimusic
Version: $version
Section: sound
Priority: optional
Architecture: amd64
Maintainer: Zhenyu Tan <26246669+theonegis@users.noreply.github.com>
Depends: libc6 (>= 2.35), libasound2 (>= 1.0.16) | libasound2t64, libgcc-s1, libfontconfig1, libfreetype6, libvulkan1, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0
Recommends: xdg-desktop-portal, libsecret-tools
Homepage: https://github.com/theonegis/BiliMusic
Description: Personal Bilibili audio player
 A native desktop audio player for personal use and learning.
EOF
dpkg-deb --root-owner-group --build "$root" "$out/bilimusic_${version}_linux_amd64.deb"
