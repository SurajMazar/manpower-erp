# The API and the worker are the same program. Build from the repository root: docker build -f deploy/api.Dockerfile .
FROM rust:1.101-bookworm@sha256:2c873f08f668851095c2df73442a1a3097ba696d5a3ad46b05b52b69cf6b2e19 AS build
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
COPY apps/api apps/api
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target cargo build --release --locked -p erp-api && cp target/release/erp-api /erp-api

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
RUN apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /nonexistent --shell /usr/sbin/nologin erp && install -d -o erp -g erp -m 0700 /data/files
COPY --from=build /erp-api /usr/local/bin/erp-api
USER 10001
ENV APP_ENV=production API_BIND=0.0.0.0:3210 STORAGE_DIR=/data/files
EXPOSE 3210
VOLUME /data/files
HEALTHCHECK --interval=15s --timeout=4s --start-period=20s CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/3210 && printf 'GET /readyz HTTP/1.0\\r\\n\\r\\n' >&3 && head -1 <&3 | grep -q ' 200 '"]
ENTRYPOINT ["erp-api"]
CMD ["serve"]
