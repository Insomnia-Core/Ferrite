#!/bin/sh
set -eu

if [ "$(uname -s)" != Darwin ]; then
    echo "Build Ferrite.app on macOS." >&2
    exit 1
fi

cd "$(dirname "$0")/.."
root=$(pwd -P)
target=$(rustc -vV | awk '/^host:/ { print $2 }')
version=$(awk -F'"' '/^version = "/ { print $2; exit }' Cargo.toml)
build_dir="$root/target"
output="$build_dir/macos"
cargo build --release --locked --target "$target" --target-dir "$build_dir"

mkdir -p "$output"
stage=$(mktemp -d "$output/.build.XXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM

app="$stage/Ferrite.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$build_dir/$target/release/ferrite" "$app/Contents/MacOS/Ferrite"
install -m 644 assets/FiraCode-OFL.txt assets/JetBrainsMono-OFL.txt "$app/Contents/Resources/"
sed "s/@VERSION@/$version/g" packaging/Info.plist.in > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

iconset="$stage/Ferrite.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/app-icon.png \
        --out "$iconset/icon_${size}x${size}.png" >/dev/null
    retina=$((size * 2))
    sips -z "$retina" "$retina" assets/app-icon.png \
        --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Ferrite.icns"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

rm -rf "$output/Ferrite.app"
mv "$app" "$output/Ferrite.app"
printf '%s\n' "$output/Ferrite.app"
