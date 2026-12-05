# syntax=docker/dockerfile:1
# Multi-stage build: static musl binary on Alpine. Runtime image is ~30 MB.

FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev build-base cmake perl
WORKDIR /app
# Compile-time checked queries use the committed .sqlx/ cache instead of a live database.
ENV SQLX_OFFLINE=true
COPY Cargo.toml Cargo.lock ./
COPY .sqlx ./.sqlx
COPY migrations ./migrations
# AI category/pricing config is embedded into the binary (include_str!).
COPY config ./config
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked && cp target/release/kaarigar /kaarigar

FROM alpine:3.20
RUN apk add --no-cache ca-certificates && adduser -D -H -u 10001 kaarigar
COPY --from=build /kaarigar /usr/local/bin/kaarigar
USER kaarigar
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --retries=5 CMD wget -qO- http://127.0.0.1:8080/health || exit 1
ENTRYPOINT ["/usr/local/bin/kaarigar"]
CMD ["serve"]
