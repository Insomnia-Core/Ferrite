#!/bin/sh
set -eu

project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
binary="$project_dir/target/release/ferrite"
if [ ! -x "$binary" ]; then
    echo "Build Ferrite first with: cargo build --release" >&2
    exit 1
fi

data_home=${XDG_DATA_HOME:-"$HOME/.local/share"}
applications_dir="$data_home/applications"
icons_dir="$data_home/icons/hicolor/256x256/apps"
mkdir -p "$applications_dir" "$icons_dir"
cp "$project_dir/assets/app-icon.png" "$icons_dir/ferrite.png"

# Escape the binary path for a quoted Desktop Entry Exec value.
escaped_binary=$(printf '%s' "$binary" | sed 's/\\/\\\\/g; s/"/\\"/g')
sed "s|@FERRITE_EXEC@|\"$escaped_binary\"|" \
    "$project_dir/packaging/ferrite.desktop.in" \
    > "$applications_dir/ferrite.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$applications_dir" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    kbuildsycoca5 --noincremental >/dev/null 2>&1 || true
fi

echo "Installed Ferrite desktop entry and icon for the current user."
