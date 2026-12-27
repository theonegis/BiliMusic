#!/usr/bin/env bash
# Build locally. No device, deployment, Git tag or GitHub access required.
set -euo pipefail
usage() { echo "用法: $0 [all|android|ios]  默认同时打包 Android 和 iOS"; }
platform=${1:-all}
if (( $# > 1 )); then usage >&2; exit 2; fi
case "$platform" in
  all|android|ios) ;;
  -h|--help) usage; exit 0 ;;
  *) usage >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
fail() { echo "$*" >&2; exit 1; }
for tool in flutter cargo zip unzip shasum; do
  command -v "$tool" >/dev/null || fail "请安装 $tool 并加入 PATH。"
done
release=$(awk '/^version:/ {print $2;exit}' pubspec.yaml)
[[ $release =~ ^([0-9]+\.[0-9]+\.[0-9]+)\+([0-9]+)$ ]] || fail "请检查 pubspec.yaml 版本号。"
version=${BASH_REMATCH[1]}
build_number=${BASH_REMATCH[2]}
prefix="bilimusic_${version}"
out="$PWD/build/packages/$version"
mkdir -p "$out"
stage=$(mktemp -d "$out/.stage.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
files=()
if [[ $platform != android ]]; then
  if [[ $(uname -s) != Darwin ]] || ! xcrun --find xcodebuild >/dev/null; then
    fail "iOS 打包需要 Mac 和 Xcode。仅打包 Android 请加 android。"
  fi
fi
if [[ $platform != ios ]]; then
  export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
  tools="$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-36.0.0}"
  for tool in apksigner zipalign aapt; do
    [[ -x "$tools/$tool" ]] || fail "找不到 ${tools}/${tool}，请检查 ANDROID_HOME 和 ANDROID_BUILD_TOOLS。"
  done
  if [[ -z ${JAVA_HOME:-} ]]; then
    for jdk in /opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home /usr/local/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home "/Applications/Android Studio.app/Contents/jbr/Contents/Home"; do
      if [[ -x "$jdk/bin/java" ]]; then export JAVA_HOME="$jdk"; break; fi
    done
  fi
  if [[ -n ${JAVA_HOME:-} ]]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
  java -version || fail "请配置 JDK 17。"
fi
flutter pub get
if [[ $platform != ios ]]; then
  echo "正在编译 Android $release …"
  flutter build apk --release --no-pub --target-platform android-arm64,android-x64
  apk="${prefix}_android_universal.apk"
  input=build/app/outputs/flutter-apk/app-release.apk
  if [[ -n ${BILIMUSIC_KEYSTORE:-} || -n ${BILIMUSIC_PASSWORD_FILE:-} ]]; then
    sh scripts/sign-android-apk.sh "$tools" "$input" "$stage/$apk" "${BILIMUSIC_KEYSTORE:?}" "${BILIMUSIC_PASSWORD_FILE:?}"
  else
    echo "使用本机 Android 调试证书签名，仅供个人安装。"
    key="$HOME/.android/debug.keystore"
    [[ -f "$key" ]] || fail "找不到调试证书。请先执行一次 flutter build apk --debug 或配置发布签名。"
    printf 'android\n' > "$stage/debug.pass"
    sh scripts/sign-android-apk.sh "$tools" "$input" "$stage/$apk" "$key" "$stage/debug.pass" androiddebugkey
  fi
  "$tools/aapt" dump badging "$stage/$apk" > "$stage/metadata"
  grep -F "versionCode='$build_number' versionName='$version'" "$stage/metadata" || fail "APK 版本校验失败。"
  for abi in arm64-v8a x86_64; do
    unzip -Z1 "$stage/$apk" "lib/$abi/libapp.so" >/dev/null
  done
  files+=("$apk")
fi
if [[ $platform != android ]]; then
  echo "正在编译 iOS ${release}，IPA 需要自行签名 …"
  flutter build ios --release --no-codesign --no-pub
  app=build/ios/iphoneos/Runner.app
  for bundle in "$app" "$app"/PlugIns/*.appex; do
    [[ $(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$bundle/Info.plist") == "$version" ]] || fail "iOS 版本校验失败。"
    [[ $(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$bundle/Info.plist") == "$build_number" ]] || fail "iOS 构建号校验失败。"
    [[ ! -e "$bundle/embedded.mobileprovision" ]] || fail "检测到个人签名描述文件，已停止打包。"
  done
  ipa="${prefix}_ios_unsigned.ipa"
  ditto --norsrc --noextattr "$app" "$stage/Payload/Runner.app"
  cp ../../LICENSE "$stage/Payload/Runner.app/BiliMusic-LICENSE.txt"
  (cd "$stage" && zip -qry -X "$ipa" Payload && unzip -tq "$ipa")
  files+=("$ipa")
fi
sums="SHA256SUMS-$platform.txt"
(cd "$stage" && shasum -a 256 "${files[@]}" > "$sums" && shasum -a 256 -c "$sums")
for file in "${files[@]}" "$sums"; do
  mv -f "$stage/$file" "$out/$file"
  echo "$out/$file"
done
