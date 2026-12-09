#!/usr/bin/env bash
set -euo pipefail

mobile="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

if [[ "${PLATFORM_NAME}" == iphonesimulator ]]; then
  platform=simulator
else
  platform=device
fi

targets=()
for arch in ${ARCHS}; do
  case "$platform:$arch" in
    device:arm64) target=aarch64-apple-ios ;;
    simulator:arm64) target=aarch64-apple-ios-sim ;;
    simulator:x86_64) target=x86_64-apple-ios ;;
    *) printf 'Unsupported iOS Rust architecture %s:%s\n' "$platform" "$arch" >&2; exit 1 ;;
  esac
  cargo build --manifest-path "$mobile/rust/Cargo.toml" --release --locked \
    --target "$target" --target-dir "$DERIVED_FILE_DIR/bilimusic-rust"
  targets+=("$DERIVED_FILE_DIR/bilimusic-rust/$target/release/libbilimusic_mobile_bridge.a")
done

if [[ ${#targets[@]} -eq 1 ]]; then
  cp "${targets[0]}" "$BUILT_PRODUCTS_DIR/libbilimusic_mobile_bridge.a"
else
  xcrun lipo -create "${targets[@]}" -output "$BUILT_PRODUCTS_DIR/libbilimusic_mobile_bridge.a"
fi
