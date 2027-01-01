# Orbitdesk server image: orbitdeskd and the web client it serves at /web/.
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Only the server and the protocol are needed in the image.
RUN sed -i 's#members = .*#members = ["crates/orbitdesk-proto", "crates/orbitdeskd"]#' Cargo.toml \
 && cargo build --release -p orbitdeskd

# The web client and the console's script: crates/orbitdesk-web and
# crates/orbitdesk-console built to WebAssembly.
FROM rust:1-bookworm AS web
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# xtask builds its Linux packages with this script, which is part of it.
COPY packaging/linux/package.sh ./packaging/linux/package.sh
RUN sed -i 's#members = .*#members = ["crates/orbitdesk-proto", "crates/orbitdesk-web", "crates/orbitdesk-console", "crates/xtask"]#' Cargo.toml \
 && cargo run -q -p xtask -- web /web

# An empty /data owned by the server's user, for the final image (it has no
# shell to make one).
FROM debian:bookworm-slim AS data
RUN mkdir -p /data && chown 10001:10001 /data && chmod 700 /data

# Distroless: glibc, CA roots and nothing else (no shell or package manager),
# about 50 MB smaller than debian-slim. User 10001 as before, so existing
# data volumes keep working.
FROM gcr.io/distroless/cc-debian12
COPY --from=data --chown=10001:10001 /data /data
COPY --from=build /src/target/release/orbitdeskd /usr/local/bin/orbitdeskd
COPY --from=web /web /usr/share/orbitdesk/web
USER 10001:10001
ENV ORBITDESK_DATA=/data ORBITDESK_BIND=0.0.0.0:21800
VOLUME /data
EXPOSE 21800 21800/udp
HEALTHCHECK --interval=30s --timeout=3s CMD ["/usr/local/bin/orbitdeskd", "health"]
ENTRYPOINT ["/usr/local/bin/orbitdeskd"]
