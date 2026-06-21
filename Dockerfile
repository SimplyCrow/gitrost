ARG RUST_VERSION=1.92.0
ARG APP_NAME=gitrost
FROM rust:${RUST_VERSION}-slim-bullseye AS build
ARG APP_NAME
WORKDIR /app


COPY ./root root
COPY ./templates templates
COPY ./src src
COPY ./Cargo.toml Cargo.toml
RUN cargo build --release

FROM debian:bullseye-slim AS final
WORKDIR /app

RUN apt-get upgrade -y && apt-get update -y
RUN apt-get install -y git

COPY --from=build /app/target/release/gitrost /app/$APP_NAME

RUN git config --global --add safe.directory '*'

EXPOSE 3000
ENTRYPOINT ./gitrost
