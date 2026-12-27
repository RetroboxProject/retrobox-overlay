# The AppImage: see build.sh
FROM rust:bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends file libxkbcommon-dev
WORKDIR /src
COPY . .
ARG PKG_VERSION
RUN scripts/package.sh --version "${PKG_VERSION}" --outdir /dist appimage

FROM scratch
COPY --from=build /dist /
