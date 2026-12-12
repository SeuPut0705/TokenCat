#!/bin/bash
# Run on macOS with Xcode, rustup and Python 3. Output: ui/macos/dist/TokenCat.app
set -euo pipefail
cd "$(dirname "$0")"
root="$(cd ../.. && pwd)"
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_TARGET_DIR="$PWD/.build/cargo"
archive=libtokencat_ffi.a
targets=(aarch64-apple-darwin x86_64-apple-darwin)

version=$(cargo metadata --manifest-path "$root/Cargo.toml" --locked --no-deps --format-version 1 |
    python3 -c 'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "tokencat-ffi"))')

rustup target add "${targets[@]}"
for target in "${targets[@]}"; do
    cargo build --manifest-path "$root/Cargo.toml" --locked -p tokencat-ffi --release --target "$target"
done
mkdir -p .build/rust
xcrun lipo -create "$CARGO_TARGET_DIR/${targets[0]}/release/$archive" \
    "$CARGO_TARGET_DIR/${targets[1]}/release/$archive" -output ".build/rust/$archive"
xcrun lipo ".build/rust/$archive" -verify_arch arm64 x86_64

binaries=()
for arch in arm64 x86_64; do
    options=(-c release --triple "$arch-apple-macosx$MACOSX_DEPLOYMENT_TARGET" --sdk "$(xcrun --sdk macosx --show-sdk-path)")
    swift build "${options[@]}" --product TokenPet
    binaries+=("$(swift build "${options[@]}" --show-bin-path)/TokenPet")
done

app=dist/TokenCat.app
exe="$app/Contents/MacOS/TokenCat"
plist="$app/Contents/Info.plist"
mkdir -p "$app/Contents/MacOS"
xcrun lipo -create "${binaries[@]}" -output "$exe"
xcrun lipo "$exe" -verify_arch arm64 x86_64
cp Info.plist "$plist"
plutil -replace CFBundleShortVersionString -string "$version" "$plist"
plutil -replace CFBundleVersion -string "$version" "$plist"
plutil -lint "$plist"
kit="$app/Contents/Resources/kit"
mkdir -p "$kit"
for previous in "$kit"/*.json; do
    if [[ -f "$previous" && ! -f "$root/ui/kit/${previous##*/}" ]]; then
        rm -f "$previous"
    fi
done
for source in "$root"/ui/kit/*.json; do
    if [[ -f "$source" ]]; then
        cp "$source" "$kit/"
    fi
done
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "Built $PWD/$app ($version)"
