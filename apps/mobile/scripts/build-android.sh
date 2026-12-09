#!/usr/bin/env bash
set -euo pipefail

ndk="$1"
target_dir="$2"
mobile="$(cd "$(dirname "$0")/.." && pwd)"
case "$(uname -s)" in
  Darwin) host=darwin-x86_64 ;;
  Linux) host=linux-x86_64 ;;
  *) printf '%s\n' 'Android Rust builds require macOS or Linux.' >&2; exit 1 ;;
esac
tools="$ndk/toolchains/llvm/prebuilt/$host/bin"
for target in aarch64-linux-android x86_64-linux-android; do
  rust_env="$(printf %s "$target" | tr "[:lower:]-" "[:upper:]_")"
  c_env="${target//-/_}"
  env "CARGO_TARGET_${rust_env}_LINKER=$tools/${target}24-clang" \
      "CC_${c_env}=$tools/${target}24-clang" "AR_${c_env}=$tools/llvm-ar" \
      cargo build --manifest-path "$mobile/rust/Cargo.toml" --release \
        --locked --target "$target" --target-dir "$target_dir"
done
