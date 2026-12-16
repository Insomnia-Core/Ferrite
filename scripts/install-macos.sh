#!/bin/sh
set -eu

die() {
    printf 'Ferrite: %s\n' "$*" >&2
    exit 1
}

download() {
    curl -qfsSL --proto '=https' --proto-redir '=https' --connect-timeout 15 --max-time 300 "$@"
}

bundle_value() {
    /usr/libexec/PlistBuddy -c "Print :$2" "$1/Contents/Info.plist"
}

is_ferrite() {
    [ ! -L "$1" ] && [ -x "$1/Contents/MacOS/Ferrite" ] &&
        [ "$(bundle_value "$1" CFBundleIdentifier)" = io.github.insomnia-core.ferrite ]
}

cleanup() {
    if [ -d "$staging/previous.app" ] && [ ! -e "$destination" ] && [ ! -L "$destination" ]; then
        if ! mv "$staging/previous.app" "$destination"; then
            printf 'Ferrite: previous installation kept at %s/previous.app\n' "$staging" >&2
            return 1
        fi
    fi
    rm -rf "$staging"
    rmdir "$lock"
}

main() {
    [ "$(uname -s)" = Darwin ] || die "this installer requires macOS."
    case ${FERRITE_MACOS_ARCH:-$(uname -m)} in
        arm64|aarch64) arch=aarch64 ;;
        x86_64) arch=x86_64 ;;
        *) die "unsupported Mac architecture." ;;
    esac
    [ "$#" -le 2 ] || die "usage: install-macos.sh [vVERSION [APP_PATH]]"

    releases=https://github.com/Insomnia-Core/Ferrite/releases
    if [ "$#" -gt 0 ]; then
        tag=$1
    else
        latest=$(download -o /dev/null -w '%{url_effective}' "$releases/latest") \
            || die "could not find the latest release."
        case $latest in
            "$releases"/tag/*) tag=${latest#"$releases/tag/"} ;;
            *) die "unexpected GitHub release URL: $latest" ;;
        esac
    fi
    printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' \
        || die "unexpected release tag: $tag"
    version=${tag#v}
    asset="Ferrite-$version-macos-$arch.zip"
    asset_url="$releases/download/$tag/$asset"

    destination=${2:-"$HOME/Applications/Ferrite.app"}
    case $destination in
        /*.app) ;;
        *) die "expected an absolute path to a .app bundle." ;;
    esac
    parent=$(dirname "$destination")
    mkdir -p "$parent"
    lock="$destination.ferrite-install-lock"
    mkdir "$lock" || die "another installation is in progress or $parent is not writable."
    staging=$(mktemp -d "$parent/.ferrite-install.XXXXXXXX") || {
        rmdir "$lock"
        die "could not stage the installation in $parent."
    }
    trap cleanup 0
    trap 'exit 1' HUP INT TERM

    if [ -e "$destination" ] || [ -L "$destination" ]; then
        is_ferrite "$destination" || die "refusing to replace $destination: it is not a Ferrite bundle."
    fi

    printf 'Downloading Ferrite %s for macOS (%s)…\n' "$version" "$arch"
    download -o "$staging/$asset" "$asset_url"
    download -o "$staging/$asset.sha256" "$asset_url.sha256"
    IFS=' ' read -r expected filename extra < "$staging/$asset.sha256" \
        || die "could not read the release checksum."
    digest=$(shasum -a 256 < "$staging/$asset")
    [ "${filename#\*}" = "$asset" ] && [ -z "$extra" ] && [ "${digest%% *}" = "$expected" ] \
        || die "the macOS archive did not match the release checksum."

    ditto -x -k "$staging/$asset" "$staging/unpacked"
    bundle="$staging/unpacked/Ferrite.app"
    is_ferrite "$bundle" && [ "$(bundle_value "$bundle" CFBundleShortVersionString)" = "$version" ] \
        || die "the archive does not contain the expected Ferrite bundle."
    codesign --verify --strict "$bundle" || die "the Ferrite bundle failed code signature verification."

    if [ -d "$destination" ]; then
        mv "$destination" "$staging/previous.app"
    fi
    mv "$bundle" "$destination"
    printf 'Installed Ferrite %s at %s.\n' "$version" "$destination"
}

main "$@"
