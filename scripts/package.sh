#!/usr/bin/env bash
# Build the retrobox-overlay .deb and/or .rpm, or its component folder, for the
# architecture of this machine.
#
#   scripts/package.sh [--version VERSION] [--outdir DIR] [deb|rpm|all|component]
#
# Needs: cargo (Rust >= rust-version in Cargo.toml), cargo-deb for the .deb,
# cargo-generate-rpm for the .rpm, and the libxkbcommon development files.
# The package metadata (dependencies, assets) lives in Cargo.toml. The
# component is DIR/overlay/, with component.ini, bin/ and share/: what goes in
# the components/ folder of retrobox-core (see its components/README.md), in the
# tarball it makes of all of Retrobox or in a checkout.
#
# --version  vMAJOR.MINOR[.PATCH] or MAJOR.MINOR[.PATCH]; a missing patch is 0.
#            A fourth numeric component (MAJOR.MINOR.PATCH.STAMP, used by the
#            continuous builds) goes only into the package version: the .deb
#            version is the whole string and the .rpm release is 1.STAMP.
#            MAJOR.MINOR.PATCH is written into Cargo.toml and Cargo.lock for
#            the build and restored afterwards. Empty or absent: keep the
#            Cargo.toml version.
# --outdir   Where the packages go (default: dist/ in the repository).
# deb|rpm|all|component  What to build (default: all, the two packages).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" >/dev/null 2>&1 && pwd -P)"
SRC="$(cd "${HERE}/.." >/dev/null 2>&1 && pwd -P)"

VERSION=""
OUTDIR="${SRC}/dist"
FORMAT="all"
BACKUP_DIR=""
STAMP=""

die() {
  echo "package.sh: $*" >&2
  exit 1
}

usage() {
  sed -n '2,22p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

# Print the version as MAJOR.MINOR.PATCH[-pre][+build] or MAJOR.MINOR.PATCH.STAMP, or die.
normalize_version() {
  local version="${1#v}"
  case "${version}" in
    *.*.*) ;;
    *.*) version="${version}.0" ;;
    *) version="${version}.0.0" ;;
  esac
  [[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+|[-+][0-9A-Za-z.-]+)?$ ]] \
    || die "'${1}' is not a version (vMAJOR.MINOR[.PATCH])"
  printf '%s\n' "${version}"
}

restore_manifests() {
  if [[ -n "${BACKUP_DIR}" ]]; then
    cp -p "${BACKUP_DIR}/Cargo.toml" "${BACKUP_DIR}/Cargo.lock" "${SRC}/"
    rm -rf "${BACKUP_DIR}"
  fi
}

# Write the version into Cargo.toml and refresh only the crate's own entry in
# Cargo.lock (--workspace leaves every dependency where the lock has it).
apply_version() {
  local version="$1"
  BACKUP_DIR="$(mktemp -d)"
  cp -p "${SRC}/Cargo.toml" "${SRC}/Cargo.lock" "${BACKUP_DIR}/"
  trap restore_manifests EXIT
  sed -i "0,/^version = .*/s//version = \"${version}\"/" "${SRC}/Cargo.toml"
  (cd "${SRC}" && cargo update --workspace --quiet)
}

# The version in Cargo.toml.
cargo_version() {
  sed -n 's/^version = "\(.*\)"$/\1/p' "${SRC}/Cargo.toml" | head -n 1
}

# This machine's architecture, named as retrobox-core names it.
machine_arch() {
  case "$(uname -m)" in
    x86_64 | amd64) echo amd64 ;;
    aarch64 | arm64) echo arm64 ;;
    *) uname -m ;;
  esac
}

# component.ini with its version and architecture filled in.
render_manifest() {
  local version="$1" arch="$2" target="$3"
  mkdir -p "$(dirname "${target}")"
  sed -e "s/@VERSION@/${version}/" -e "s/@ARCH@/${arch}/" \
    "${SRC}/component.ini" > "${target}"
}

# The component, as retrobox-core has it in components/.
build_component() {
  local version="$1" root="${OUTDIR}/overlay"
  rm -rf "${root}"
  install -d "${root}/bin" "${root}/share"
  install -m 644 "${SRC}/target/component.ini" "${root}/component.ini"
  printf '%s\n' "${version}" > "${root}/VERSION"
  install -m 755 "${SRC}/target/release/retrobox-overlay" \
    "${SRC}/target/release/retrobox-inputd" "${root}/bin/"
  cp -R "${SRC}/share/settings" "${root}/share/"
  install -m 644 "${SRC}/data/retrobox-inputd.service" "${root}/share/"
  install -m 644 "${SRC}/data/overlay.ini" "${root}/share/overlay.ini.example"
  install -m 644 "${SRC}/README.md" "${SRC}/LICENSE" "${root}/"
  install -d "${root}/share/licenses/icons"
  install -m 644 "${SRC}/assets/icons/NOTICE" "${SRC}/assets/icons/LICENSE-remixicon" \
    "${SRC}/assets/icons/LICENSE-lucide" "${SRC}/assets/icons/LICENSE-emulationstation" \
    "${root}/share/licenses/icons/"
}

while (($# > 0)); do
  case "$1" in
    --version)
      (($# >= 2)) || die "--version needs a value"
      VERSION="$2"
      shift 2
      ;;
    --outdir)
      (($# >= 2)) || die "--outdir needs a value"
      OUTDIR="$2"
      shift 2
      ;;
    deb | rpm | all | component)
      FORMAT="$1"
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *) die "unknown option: $1" ;;
  esac
done

command -v cargo >/dev/null 2>&1 || die "cargo not found"
if [[ "${FORMAT}" == deb || "${FORMAT}" == all ]]; then
  cargo deb --version >/dev/null 2>&1 \
    || die "cargo-deb not found (cargo install cargo-deb --locked)"
fi
if [[ "${FORMAT}" == rpm || "${FORMAT}" == all ]]; then
  cargo generate-rpm --version >/dev/null 2>&1 \
    || die "cargo-generate-rpm not found (cargo install cargo-generate-rpm --locked)"
fi

mkdir -p "${OUTDIR}"
OUTDIR="$(cd "${OUTDIR}" >/dev/null 2>&1 && pwd -P)"

cd "${SRC}"
if [[ -n "${VERSION}" ]]; then
  # (a separate assignment, so that a version that does not validate stops the script)
  VERSION="$(normalize_version "${VERSION}")"
  CARGO_VERSION="${VERSION}"
  if [[ "${VERSION}" =~ ^([0-9]+\.[0-9]+\.[0-9]+)\.([0-9]+)$ ]]; then
    CARGO_VERSION="${BASH_REMATCH[1]}"
    STAMP="${BASH_REMATCH[2]}"
  fi
  apply_version "${CARGO_VERSION}"
fi

cargo build --release --locked

PACKAGE_VERSION="${VERSION:-$(cargo_version)}"
ARCH="$(machine_arch)"
render_manifest "${PACKAGE_VERSION}" "${ARCH}" "${SRC}/target/component.ini"

if [[ "${FORMAT}" == deb || "${FORMAT}" == all ]]; then
  deb_args=()
  [[ -n "${STAMP}" ]] && deb_args+=(--deb-version "${VERSION}")
  cargo deb --no-build "${deb_args[@]}" --output "${OUTDIR}/"
fi
if [[ "${FORMAT}" == rpm || "${FORMAT}" == all ]]; then
  rpm_args=()
  [[ -n "${STAMP}" ]] && rpm_args+=(--set-metadata "release = \"1.${STAMP}\"")
  cargo generate-rpm "${rpm_args[@]}" --output "${OUTDIR}/"
fi
if [[ "${FORMAT}" == component ]]; then
  build_component "${PACKAGE_VERSION}"
fi

echo "package.sh: packages in ${OUTDIR}:"
ls -l "${OUTDIR}"
