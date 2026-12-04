#!/usr/bin/env sh
set -eu
cd "$(dirname "$0")/../.."
workspace=$(pwd)
android_overrides=$(python3 app/android/slint-ime.py)
# cargo-apk launches Cargo itself. Its working directory supplies the scoped override.
cd "$android_overrides"
exec cargo apk build --manifest-path "$workspace/Cargo.toml" -p arx-demo --lib "$@"
