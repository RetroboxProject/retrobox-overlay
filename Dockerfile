# The AppImage: see build.sh
FROM rust:bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends file libxkbcommon-dev
WORKDIR /src
COPY . .
ARG PKG_VERSION
RUN scripts/build-appimage.sh "${PKG_VERSION}" /dist

FROM scratch
COPY --from=build /dist /
