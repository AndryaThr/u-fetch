# Image de `ufetch` (plan 34), construite depuis la racine du dépôt :
#   docker build -f apps/cli/Dockerfile -t ufetch .                    (Alpine)
#   docker build -f apps/cli/Dockerfile --target distroless -t ufetch . (sans shell)
#   docker run --rm -v "$PWD:/work" ufetch run ./shop
# `cargo xtask package --docker` en tire l'archive Linux (étape `export`).

FROM rust:1-alpine AS build
RUN apk add --no-cache build-base linux-headers perl
WORKDIR /src
COPY . .
RUN cargo build --locked --profile release-cli -p ufetch \
 && cp "$(find target -path '*release-cli/ufetch' -type f | head -n 1)" /ufetch \
 && /ufetch --version

FROM scratch AS export
COPY --from=build /ufetch /ufetch

FROM gcr.io/distroless/static-debian12:nonroot AS distroless
COPY --from=build /ufetch /usr/local/bin/ufetch
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/ufetch"]

FROM alpine:3 AS alpine
RUN apk add --no-cache ca-certificates git
COPY --from=build /ufetch /usr/local/bin/ufetch
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/ufetch"]
