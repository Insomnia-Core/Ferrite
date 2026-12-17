#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
test "$(dpkg --print-architecture)" = amd64
version=$(awk -F'"' '/^version = "/ { print $2; exit }' Cargo.toml)
export FERRITE_APT_PACKAGE=1
export CARGO_TARGET_DIR="$PWD/target/deb-build"
cargo build --release --locked

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
package="$stage/package"
install -Dm755 "$CARGO_TARGET_DIR/release/ferrite" "$package/usr/bin/ferrite"
install -Dm644 assets/app-icon.png "$package/usr/share/icons/hicolor/256x256/apps/ferrite.png"
install -Dm644 /dev/null "$package/usr/share/applications/ferrite.desktop"
sed 's|@FERRITE_EXEC@|/usr/bin/ferrite|' packaging/ferrite.desktop.in \
    > "$package/usr/share/applications/ferrite.desktop"
install -Dm644 assets/FiraCode-OFL.txt "$package/usr/share/doc/ferrite/FiraCode-OFL.txt"
install -Dm644 assets/JetBrainsMono-OFL.txt "$package/usr/share/doc/ferrite/JetBrainsMono-OFL.txt"

# dpkg-shlibdeps finds linked libraries and their minimum versions. The
# remaining dependencies cover fonts and libraries loaded at runtime.
mkdir "$stage/debian" "$package/DEBIAN"
printf 'Source: ferrite\n\nPackage: ferrite\nArchitecture: amd64\n' > "$stage/debian/control"
depends=$(cd "$stage" && dpkg-shlibdeps -O "$package/usr/bin/ferrite")
depends=${depends#shlibs:Depends=}
cat > "$package/DEBIAN/control" <<EOF
Package: ferrite
Version: $version-1
Architecture: amd64
Maintainer: Ferrite maintainers <Insomnia-Core@users.noreply.github.com>
Section: x11
Priority: optional
Depends: $depends, fontconfig, fonts-dejavu-core, libwayland-client0, libwayland-cursor0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxrandr2, libxrender1
Homepage: https://github.com/Insomnia-Core/Ferrite
Description: Lightweight graphical terminal emulator
 Ferrite opens your usual shell in a customizable X11 or Wayland window.
EOF

mkdir -p target/deb
dpkg-deb --root-owner-group --build "$package" "target/deb/ferrite_${version}-1_amd64.deb"
