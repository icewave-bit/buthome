#!/bin/sh
# Build the AGM M5 home APK: Rust armv7 library plus the Home activity manifest.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
SDK="${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}"
NDK="${ANDROID_NDK_HOME:-$SDK/ndk/27.2.12479018}"
export ANDROID_NDK_HOME="$NDK"
export ANDROID_SDK_ROOT="$SDK"

BUILD_TOOLS=$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)
AAPT2="$BUILD_TOOLS/aapt2"
ZIPALIGN="$BUILD_TOOLS/zipalign"
APKSIGNER="$BUILD_TOOLS/apksigner"
PLATFORM="$SDK/platforms/android-27/android.jar"

if [ ! -x "$AAPT2" ] || [ ! -f "$PLATFORM" ]; then
    echo "Android SDK platform 27 and build-tools are required under $SDK" >&2
    exit 1
fi

BUILD_FILE="$ROOT/BUILD"
CURRENT=0
if [ -f "$BUILD_FILE" ]; then
    CURRENT=$(tr -cd '0-9' < "$BUILD_FILE")
    CURRENT=${CURRENT:-0}
fi
NEXT=$((CURRENT + 1))
printf '%s\n' "$NEXT" > "$BUILD_FILE"
echo "Build $NEXT"

cargo build --manifest-path "$ROOT/Cargo.toml" --release --target armv7-linux-androideabi

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

"$AAPT2" compile --dir "$ROOT/android/res" -o "$STAGE/resources.zip"
"$AAPT2" link \
    -o "$STAGE/base.apk" \
    --manifest "$ROOT/android/AndroidManifest.xml" \
    -I "$PLATFORM" \
    --min-sdk-version 27 \
    --target-sdk-version 27 \
    --version-code "$NEXT" \
    --version-name "$NEXT" \
    "$STAGE/resources.zip"

LIBDIR="$STAGE/lib/armeabi-v7a"
mkdir -p "$LIBDIR"
cp "$ROOT/target/armv7-linux-androideabi/release/liband_home.so" "$LIBDIR/liband_home.so"

CLASSES="$STAGE/classes"
mkdir -p "$CLASSES"
javac --release 8 -classpath "$PLATFORM" -d "$CLASSES" \
    "$ROOT/android/src/dev/and/home/HomeActivity.java"
"$BUILD_TOOLS/d8" --min-api 27 --output "$STAGE" "$CLASSES/dev/and/home/HomeActivity.class"

(
    cd "$STAGE"
    zip -q -0 base.apk lib/armeabi-v7a/liband_home.so classes.dex
)

"$ZIPALIGN" -f -p 4 "$STAGE/base.apk" "$STAGE/aligned.apk"

KEYSTORE="$ROOT/debug.keystore"
if [ ! -f "$KEYSTORE" ]; then
    keytool -genkeypair -v \
        -keystore "$KEYSTORE" \
        -storepass android \
        -keypass android \
        -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=AND Home, OU=AND, O=AND, L=Local, S=Local, C=US"
fi

mkdir -p "$ROOT/dist"
"$APKSIGNER" sign \
    --ks "$KEYSTORE" \
    --ks-pass pass:android \
    --key-pass pass:android \
    --out "$ROOT/dist/and-home.apk" \
    "$STAGE/aligned.apk"

echo "Wrote $ROOT/dist/and-home.apk"
