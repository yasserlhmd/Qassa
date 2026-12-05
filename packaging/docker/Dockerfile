# syntax=docker/dockerfile:1
#
# Headless Qassa for servers and scripts: the `qassa` command line, no window.
# Image: ghcr.io/yasserlhmd/qassa (built by .github/workflows/docker.yml).
#
# Build from the repository root:
#   docker build -f packaging/docker/Dockerfile -t qassa .
#
# Use (files in the current folder are at /work):
#   docker run --rm -v "$PWD:/work" ghcr.io/yasserlhmd/qassa --help
#   docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" ghcr.io/yasserlhmd/qassa batch clips -o done --style calm-vlog
#
# The image runs as uid 1000. If your own user id is different, add
# --user "$(id -u):$(id -g)" so qassa can write into the folder and the
# videos it makes belong to you, not to another user.

# --- build -------------------------------------------------------------------
# Ubuntu 24.04, like the CI builds: FFmpeg 6.1 libraries.
FROM ubuntu:24.04 AS build
ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl cmake clang libclang-dev pkg-config git \
      libavcodec-dev libavformat-dev libavutil-dev libswscale-dev libswresample-dev \
      libavfilter-dev libavdevice-dev libasound2-dev \
    && rm -rf /var/lib/apt/lists/*
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/root/.cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p qassa-cli \
    && install -Dm755 target/release/qassa /out/qassa

# --- run ---------------------------------------------------------------------
FROM ubuntu:24.04
ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates libgomp1 libasound2t64 \
      libavcodec60 libavformat60 libavutil58 libswscale7 libswresample4 \
      libavfilter9 libavdevice60 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /out/qassa /usr/local/bin/qassa
LABEL org.opencontainers.image.title="Qassa (command line)" \
      org.opencontainers.image.description="Headless Qassa video editor command line" \
      org.opencontainers.image.source="https://github.com/yasserlhmd/Qassa" \
      org.opencontainers.image.licenses="GPL-3.0-or-later"
# AI models download into the cache folder; mount a volume there to keep them.
ENV XDG_CACHE_HOME=/cache XDG_DATA_HOME=/cache
# ubuntu:24.04 already has a normal user "ubuntu" (uid 1000); run as that, not root.
RUN mkdir -p /work /cache && chown ubuntu:ubuntu /work /cache
USER ubuntu
WORKDIR /work
ENTRYPOINT ["qassa"]
CMD ["--help"]
