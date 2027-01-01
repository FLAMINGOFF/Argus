FROM rust:1.94.0-slim-bookworm@sha256:a86cada82e36ebd7a9bffed7548792c55a952fdb20718eea9278a936bcb76e62 AS build
ENV CARGO_TARGET_DIR=/build CARGO_INCREMENTAL=0
RUN --mount=type=secret,id=proxy_ca \
    --mount=type=bind,target=/src,ro \
    --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build \
    if [ -r /run/secrets/proxy_ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/proxy_ca; fi; \
    cd /src && cargo build --release --locked -j 3 -p argus-server && \
    install -m 755 /build/release/argus-server /usr/local/bin/argus-server

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /usr/local/bin/argus-server /usr/local/bin/argus-server
COPY licenses/ /usr/share/doc/argus/licenses/
COPY THIRD_PARTY.md /usr/share/doc/argus/
RUN chmod 0555 /usr/share/doc/argus /usr/share/doc/argus/licenses && \
    chmod 0444 /usr/share/doc/argus/THIRD_PARTY.md /usr/share/doc/argus/licenses/*
USER 10001:10001
EXPOSE 8042
HEALTHCHECK --interval=15s --timeout=5s --retries=4 CMD ["argus-server","healthcheck"]
ENTRYPOINT ["argus-server"]
CMD ["serve"]
