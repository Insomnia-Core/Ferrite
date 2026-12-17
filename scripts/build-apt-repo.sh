#!/bin/sh
set -eu

if [ "$#" -ne 2 ]; then
    echo "Usage: $0 PACKAGE.deb NEW_REPOSITORY_DIRECTORY" >&2
    exit 2
fi

key="$(cd "$(dirname "$0")/.." && pwd)/packaging/ferrite-archive-keyring.asc"
fingerprint=$(gpg --batch --show-keys --with-colons "$key" | awk -F: '$1 == "fpr" && !seen++ { print $10 }')
mkdir "$2"
install -Dm644 "$1" "$2/pool/main/f/ferrite/$(basename "$1")"
install -m644 "$key" "$2/ferrite-archive-keyring.asc"
cd "$2"

index=dists/stable/main/binary-amd64
mkdir -p "$index"
dpkg-scanpackages --arch amd64 pool > "$index/Packages"
gzip -n -c "$index/Packages" > "$index/Packages.gz"
(
    cd dists/stable
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin=Ferrite \
        -o APT::FTPArchive::Release::Label=Ferrite \
        -o APT::FTPArchive::Release::Suite=stable \
        -o APT::FTPArchive::Release::Codename=stable \
        -o APT::FTPArchive::Release::Architectures=amd64 \
        -o APT::FTPArchive::Release::Components=main \
        -o APT::FTPArchive::Release::Acquire-By-Hash=yes \
        release . > ../Release
    mv ../Release Release
    gpg --batch --local-user "$fingerprint" --digest-algo SHA256 \
        --output InRelease --clearsign Release
    gpg --batch --local-user "$fingerprint" --digest-algo SHA256 \
        --output Release.gpg --armor --detach-sign Release
)

for algorithm in SHA256 SHA512; do
    case "$algorithm" in
        SHA256) checksum=sha256sum ;;
        SHA512) checksum=sha512sum ;;
    esac
    mkdir -p "$index/by-hash/$algorithm"
    for file in "$index/Packages" "$index/Packages.gz"; do
        hash=$("$checksum" < "$file")
        cp "$file" "$index/by-hash/$algorithm/${hash%% *}"
    done
done
