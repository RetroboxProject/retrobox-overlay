#!/usr/bin/env bash
# Builds the AppImage in a container of Debian 12, with Docker, and leaves it in dist/.
#
#   ./build.sh [amd64|arm64]        (default: for this machine)
#
# PKG_VERSION     its version (default: the last tag of git and the date)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

arch="${1:-$(docker version --format '{{.Server.Arch}}')}"
version="${PKG_VERSION:-$(.github/scripts/continuous-version.sh)}"
docker buildx build --platform "linux/${arch}" --build-arg "PKG_VERSION=${version}" --output dist .
echo "build.sh: version ${version} in dist/"
