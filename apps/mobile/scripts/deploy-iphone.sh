#!/usr/bin/env bash
# Deploy the Release player with Personal Team signing, leaving Xcode settings intact.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
if [[ $# -gt 1 || ${1:-} == -h || ${1:-} == --help ]]; then
  echo "用法: $0 [iPhone 设备 ID]  （默认选择唯一已连接的 iOS 真机）"
  exit 0
fi
for tool in flutter python3 xcrun cargo; do
  command -v "$tool" >/dev/null || { echo "缺少 $tool，请先安装并配置 PATH。" >&2; exit 1; }
done
xcrun --find devicectl >/dev/null
work="$(mktemp -d /private/tmp/bilimusic-sign.XXXXXXXX)"
trap 'rm -rf -- "$work"' EXIT
echo "检查已连接的 iPhone…"
flutter devices --machine --device-timeout 10 > "$work/devices.json"
device="$(python3 - "$work/devices.json" "${1:-}" <<'PY'
import json, sys
with open(sys.argv[1]) as stream:
    devices = [d for d in json.load(stream) if d.get("targetPlatform") == "ios"
               and not d.get("emulator") and d.get("isSupported", True)]
if sys.argv[2]:
    devices = [d for d in devices if d["id"] == sys.argv[2]]
if not devices:
    sys.exit("找不到可用真机。请解锁 iPhone，通过 USB 连接并信任 Mac，或检查 Xcode 无线配对后重试。")
if len(devices) > 1:
    for d in devices:
        print(d["name"], d["id"], file=sys.stderr)
    sys.exit("检测到多台设备，请在脚本命令后加上目标设备 ID。")
print(devices[0]["id"])
PY
)"
# Fail safely if new entitlements are added: only omit the widget's shared group.
python3 - "$work/player.entitlements" <<'PY'
import plistlib, sys
for target in ("Runner", "NowPlayingWidget"):
    with open(f"ios/{target}/{target}.entitlements","rb") as stream:
        permissions = plistlib.load(stream)
    permissions.pop("com.apple.security.application-groups", None)
    if permissions:
        sys.exit(f"{target} 有额外的签名权限，请先检查项目配置。")
with open(sys.argv[1],"wb") as stream:
    plistlib.dump({},stream)
PY
printf 'CODE_SIGN_ENTITLEMENTS = %s/player.entitlements\n' "$work" > "$work/signing.xcconfig"
echo "编译 iOS Release，本次签名关闭小组件的共享数据权限…"
XCODE_XCCONFIG_FILE="$work/signing.xcconfig" flutter build ios --release
app=build/ios/iphoneos/Runner.app
bundle="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Info.plist")"
echo "正在安装 $bundle …"
xcrun devicectl device install app --device "$device" "$app"
echo "已安装，正在启动…"
if ! xcrun devicectl device process launch --device "$device" "$bundle"; then
  echo "安装成功，启动失败。请解锁手机并检查「设置 → 通用 → VPN 与设备管理」中的开发者信任、开发者模式和签名有效期。" >&2
  exit 2
fi
echo "BiliMusic 已安装，系统已接受启动请求。"
