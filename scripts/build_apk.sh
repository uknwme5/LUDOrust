#!/bin/sh
# Build a signed, installable LUDOrust APK using only command-line Android
# build tools (no Gradle): cargo -> aapt2 -> zipalign.py -> apksigner.
#
# Requirements:
#   - Rust toolchain targeting aarch64-linux-android (Termux: pkg install rust)
#   - aapt2, apksigner, keytool (Termux: pkg install aapt2 apksigner openjdk-17)
#   - an Android platform android.jar (set ANDROID_JAR if not in the default cache)
#   - a keystore (set LUDO_KEYSTORE / LUDO_KEYSTORE_PASS_FILE, or use the defaults)
#
# Usage:
#   scripts/build_apk.sh            # build + sign + verify
#   scripts/build_apk.sh --no-build # reuse target/release/libludo.so
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION_NAME="1.0.0"
VERSION_CODE="1"
ANDROID_JAR="${ANDROID_JAR:-$HOME/.cache/android-sdk/platform-35/android-35/android.jar}"
KEYSTORE="${LUDO_KEYSTORE:-$HOME/.android/ludorust.keystore}"
KEY_ALIAS="${LUDO_KEY_ALIAS:-ludorust}"
PASS_FILE="${LUDO_KEYSTORE_PASS_FILE:-$HOME/.android/ludorust.keystore.pass}"
MIN_SDK=24
TARGET_SDK=35

for tool in aapt2 apksigner cargo python3; do
    command -v "$tool" >/dev/null 2>&1 || { echo "error: '$tool' not found in PATH" >&2; exit 1; }
done
[ -f "$ANDROID_JAR" ] || { echo "error: android.jar not found at $ANDROID_JAR (set ANDROID_JAR)" >&2; exit 1; }
[ -f "$KEYSTORE" ] || { echo "error: keystore not found at $KEYSTORE (set LUDO_KEYSTORE)" >&2; exit 1; }
[ -f "$PASS_FILE" ] || { echo "error: keystore password file not found at $PASS_FILE" >&2; exit 1; }

BUILD="$ROOT/build/apk"
rm -rf "$BUILD"
mkdir -p "$BUILD" "$ROOT/dist"

if [ "${1:-}" != "--no-build" ]; then
    echo "==> cargo build --release --lib (aarch64-linux-android)"
    cargo build --release --lib
fi
SO="$ROOT/target/release/libludo.so"
[ -f "$SO" ] || { echo "error: $SO was not produced" >&2; exit 1; }

# Android 15+ can run with 16 KB pages; make sure the ELF segments are aligned.
max_page="$(readelf -lW "$SO" | awk '/ LOAD / {print $NF}' | sort -u | tail -1)"
echo "==> libludo.so size=$(stat -c %s "$SO") bytes, LOAD align=$max_page"

echo "==> aapt2 compile"
aapt2 compile --dir android/res -o "$BUILD/res.zip"

echo "==> aapt2 link"
aapt2 link \
    -o "$BUILD/base.apk" \
    -I "$ANDROID_JAR" \
    --manifest android/AndroidManifest.xml \
    -R "$BUILD/res.zip" \
    --min-sdk-version "$MIN_SDK" \
    --target-sdk-version "$TARGET_SDK" \
    --version-code "$VERSION_CODE" \
    --version-name "$VERSION_NAME" \
    --auto-add-overlay

echo "==> add native library + zipalign (16 KB .so alignment)"
python3 scripts/zipalign.py "$BUILD/base.apk" "$BUILD/aligned.apk" "arm64-v8a=$SO"

OUT="$ROOT/dist/LUDOrust-v$VERSION_NAME.apk"
echo "==> apksigner sign"
apksigner sign \
    --ks "$KEYSTORE" \
    --ks-type PKCS12 \
    --ks-key-alias "$KEY_ALIAS" \
    --ks-pass "file:$PASS_FILE" \
    --alignment-preserved \
    --out "$OUT" \
    "$BUILD/aligned.apk"

echo "==> apksigner verify"
apksigner verify --verbose --print-certs "$OUT" | sed 's/^/    /'
echo "==> alignment"
python3 scripts/zipalign.py --verify-only "$OUT"
echo "==> badging"
aapt2 dump badging "$OUT" | grep -E "^(package|sdkVersion|targetSdkVersion|application-label|launchable-activity|native-code)" | sed 's/^/    /'

echo
echo "Built: $OUT ($(stat -c %s "$OUT") bytes)"
sha256sum "$OUT"
