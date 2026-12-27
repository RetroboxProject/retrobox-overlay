#!/usr/bin/env bash
# Builds the AppImage, for the architecture of this machine:
# retrobox-overlay-<x86_64|aarch64>.AppImage.
#
#   scripts/build-appimage.sh VERSION OUTDIR
#
# build.sh runs it in a container. It needs cargo, curl, file and the development
# files of libxkbcommon.
#
# It runs by itself, but it is a component of retrobox-core, whose install.sh unpacks
# it in components/overlay: component.ini is at its root, with the unit of the input
# daemon and its page of settings in share/.
#
# VERSION is [v]MAJOR.MINOR[.PATCH[.STAMP]] (a missing patch is 0; the continuous builds
# have a stamp). The program shows MAJOR.MINOR.PATCH, which is written into Cargo.toml
# and Cargo.lock for the build and restored afterwards.
set -euo pipefail

die() {
  echo "build-appimage.sh: $*" >&2
  exit 1
}

(($# == 2)) || die "usage: build-appimage.sh VERSION OUTDIR"
version="${1#v}"
[[ "${version}" == *.*.* ]] || version="${version}.0"
[[ "${version}" =~ ^([0-9]+\.[0-9]+\.[0-9]+)(\.[0-9]+)?$ ]] || die "'$1' is not a version"
program_version="${BASH_REMATCH[1]}"
mkdir -p "$2"
outdir="$(cd "$2" && pwd -P)"
cd "$(dirname "${BASH_SOURCE[0]}")/.."

machine="$(uname -m)"
case "${machine}" in
  x86_64) arch=amd64 ;;
  aarch64) arch=arm64 ;;
  *) die "there is no AppImage for ${machine}" ;;
esac
APPIMAGETOOL="https://github.com/AppImage/appimagetool/releases/download/1.9.1"
APPIMAGE_RUNTIME="https://github.com/AppImage/type2-runtime/releases/download/20251108"

work="$(mktemp -d)"
cp -p Cargo.toml Cargo.lock "${work}/"
trap 'cp -p "${work}/Cargo.toml" "${work}/Cargo.lock" . && rm -rf "${work}"' EXIT
sed -i "0,/^version = .*/s//version = \"${program_version}\"/" Cargo.toml
# (only the entries of this project in Cargo.lock: every dependency stays where it is)
cargo update --workspace --quiet
cargo build --release --locked

root="${work}/AppDir"
install -d "${root}/bin" "${root}/share/licenses/icons" "${root}/share/licenses/help"
install -m 755 target/release/retrobox-overlay target/release/retrobox-inputd "${root}/bin/"
sed -e "s/@VERSION@/${version}/" -e "s/@ARCH@/${arch}/" component.ini > "${root}/component.ini"
cp -R share/settings "${root}/share/"
install -m 644 data/retrobox-inputd.service "${root}/share/"
install -m 644 data/overlay.ini "${root}/share/overlay.ini.example"
install -m 644 README.md LICENSE "${root}/"
install -m 644 assets/help/NOTICE "${root}/share/licenses/help/"
install -m 644 assets/icons/NOTICE assets/icons/LICENSE-* "${root}/share/licenses/icons/"
ln -s bin/retrobox-overlay "${root}/AppRun"
# (it must have both, though nothing shows them)
printf '[Desktop Entry]\nType=Application\nName=retrobox-overlay\nExec=retrobox-overlay\nIcon=retrobox-overlay\nCategories=Game;\n' \
  > "${root}/retrobox-overlay.desktop"
printf '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>\n' > "${root}/retrobox-overlay.svg"

curl -fsSL -o "${work}/appimagetool" "${APPIMAGETOOL}/appimagetool-${machine}.AppImage"
curl -fsSL -o "${work}/runtime" "${APPIMAGE_RUNTIME}/runtime-${machine}"
chmod +x "${work}/appimagetool"
ARCH="${machine}" APPIMAGE_EXTRACT_AND_RUN=1 "${work}/appimagetool" --no-appstream \
  --runtime-file "${work}/runtime" "${root}" "${outdir}/retrobox-overlay-${machine}.AppImage"
