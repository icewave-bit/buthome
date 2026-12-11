#!/bin/sh
set -eu
NDK="${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to the Android NDK}"
HOST=$(ls "$NDK/toolchains/llvm/prebuilt")
exec "$NDK/toolchains/llvm/prebuilt/$HOST/bin/armv7a-linux-androideabi27-clang" "$@"
