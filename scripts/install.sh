#!/bin/sh
set -eu

die() {
    printf 'Ferrite: %s\n' "$*" >&2
    exit 1
}

download() {
    curl -qfsSL --proto '=https' --proto-redir '=https' --connect-timeout 15 --max-time 300 "$@"
}

main() {
    [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] \
        || die "the AppImage requires Linux x86_64."
    command -v curl >/dev/null || die "curl is required."
    command -v sha256sum >/dev/null || die "sha256sum is required."

    releases=https://github.com/Insomnia-Core/Ferrite/releases
    if [ "$#" -gt 0 ]; then
        # The in-app updater passes the exact release approved by the user.
        tag=$1
    else
        latest=$(download -o /dev/null -w '%{url_effective}' "$releases/latest") \
            || die "could not find the latest release."
        tag=${latest#"$releases/tag/"}
    fi
    printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' \
        || die "unexpected release tag: $tag"
    asset="Ferrite-${tag#v}-x86_64.AppImage"
    asset_url="$releases/download/$tag/$asset"

    binary=${2:-"$HOME/.local/bin/ferrite"}
    bin_dir=$(dirname -- "$binary")
    data_home=${XDG_DATA_HOME:-"$HOME/.local/share"}
    applications_dir="$data_home/applications"
    icons_dir="$data_home/icons/hicolor/256x256/apps"
    mkdir -p "$bin_dir"
    staging=$(mktemp -d "$bin_dir/.ferrite-install.XXXXXXXX")
    trap 'rm -rf -- "$staging"' 0
    trap 'exit 1' HUP INT TERM

    printf 'Downloading Ferrite %s…\n' "${tag#v}"
    download -o "$staging/$asset" "$asset_url"
    download -o "$staging/$asset.sha256" "$asset_url.sha256"
    IFS=' ' read -r expected filename extra < "$staging/$asset.sha256" \
        || die "could not read the release checksum."
    digest=$(sha256sum < "$staging/$asset")
    [ "${filename#\*}" = "$asset" ] && [ -z "$extra" ] && [ "${digest%% *}" = "$expected" ] \
        || die "the AppImage did not match the release checksum."

    chmod 755 "$staging/$asset"
    if [ "$#" -eq 2 ]; then
        # A running AppImage can be replaced by rename without unmounting it.
        mv -fT "$staging/$asset" "$binary"
        exit 0
    fi
    (cd "$staging" && "./$asset" --appimage-extract >/dev/null)
    appdir="$staging/squashfs-root"

    # Exec is unescaped once by the desktop entry parser, then parsed as a
    # quoted argument. Percent signs also need escaping as field codes.
    escaped_binary=$(printf '%s\n' "$binary" | sed 's/\\/\\\\\\\\/g; s/["$`]/\\\\&/g; s/%/%%/g')
    FERRITE_DESKTOP_BINARY=$escaped_binary awk '
        /^Exec=/ { print "Exec=\"" ENVIRON["FERRITE_DESKTOP_BINARY"] "\""; next }
        { print }
    ' "$appdir/ferrite.desktop" > "$staging/ferrite.desktop"

    mkdir -p "$applications_dir" "$icons_dir"
    install -m 644 -T "$appdir/usr/share/icons/hicolor/256x256/apps/ferrite.png" "$icons_dir/ferrite.png"
    install -m 644 -T "$staging/ferrite.desktop" "$applications_dir/ferrite.desktop"
    mv -fT "$staging/$asset" "$binary"
    printf 'Installed Ferrite %s at %s and added it to the applications menu.\n' "${tag#v}" "$binary"
}

main "$@"
