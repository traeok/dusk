#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
export CARGO_TARGET_DIR="$PWD/target"

case "$PLATFORM_NAME" in
    iphoneos) target=aarch64-apple-ios ;;
    iphonesimulator) target=aarch64-apple-ios-sim ;;
    *) echo "Unsupported platform: $PLATFORM_NAME" >&2; exit 1 ;;
esac

# Use the SDK and toolchain selected by Xcode, including for C dependencies.
export CC="$TOOLCHAIN_DIR/usr/bin/clang"
export CARGO_TARGET_AARCH64_APPLE_IOS_LINKER="$CC"
export CARGO_TARGET_AARCH64_APPLE_IOS_SIM_LINKER="$CC"
export IPHONEOS_DEPLOYMENT_TARGET
export SDKROOT

case "$CONFIGURATION" in
    Debug) profile=debug; set -- ;;
    Release) profile=release; set -- --release ;;
    *) echo "Unsupported configuration: $CONFIGURATION" >&2; exit 1 ;;
esac

cargo build --locked --bin dusk --target "$target" "$@"
mkdir -p "$TARGET_BUILD_DIR/$(dirname "$EXECUTABLE_PATH")"
install -m 755 "$CARGO_TARGET_DIR/$target/$profile/dusk" "$TARGET_BUILD_DIR/$EXECUTABLE_PATH"
