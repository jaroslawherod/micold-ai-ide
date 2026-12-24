# syntax=docker/dockerfile:1
# The orchestrator image (#1981, FR-001): `micold-daemon orchestrator` on distroless cc, UID 65532.
# Named by specs/1722-rn-client-k8s/plan.md: ghcr.io/jaroslawherod/micold-orchestrator (`:dev`
# locally and in CI). Build from the repository root:
#
#   docker build -f packaging/orchestrator/Dockerfile -t ghcr.io/jaroslawherod/micold-orchestrator:dev .
#
# The builder is the Debian 12 (bookworm) rust image, so the binary's glibc matches the
# distroless cc-debian12 runtime. All bases are digest-pinned; bump them together.
#
# #2473: CI compiles the binaries once (scripts/e2e/e2e-images.sh) and builds the images from them with
# `--build-arg BIN_SOURCE=prebuilt` (+ `PREBUILT_DIR`, the directory of the build context that holds
# them); every <name>-bin stage below then copies from the prebuilt stage and the compile stages are
# never built. The default, `compiled`, is the plain build of the header.
ARG BIN_SOURCE=compiled
ARG PREBUILT_DIR=e2e-bin/plain

FROM docker.io/library/rust:1.97-bookworm@sha256:0e2bcaef56d041a486784e54104a81aebe0da44bd03019bd70bc0401e42e4a97 AS builder
WORKDIR /src
COPY . .
# .cargo/config.toml points the target dir at target-shared/ for the checkouts; the image builds
# into its own. rust-toolchain.toml is left out by .dockerignore, so the image's toolchain builds.
ENV CARGO_TARGET_DIR=/build/target
# #1733: the e2e build passes `--build-arg CARGO_FEATURES=auth-test-control` (the AUTH_TEST_CONTROL
# hook, scripts/e2e/e2e-kind.sh); the release image is built with none.
ARG CARGO_FEATURES=""
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked -p micold-orchestrator --bin micold-daemon ${CARGO_FEATURES:+--features "$CARGO_FEATURES"} \
    && install -m 0755 /build/target/release/micold-daemon /micold-daemon

# Where the daemon binary comes from: the compile above, or the prebuilt one (#2473).
FROM builder AS daemon-compiled
FROM scratch AS daemon-prebuilt
ARG PREBUILT_DIR
COPY ${PREBUILT_DIR}/micold-daemon /micold-daemon
FROM daemon-${BIN_SOURCE} AS daemon-bin

# The daemon image (`--target daemon`, scripts/local-stack/local-stack-kind.sh): the same binary on Node 24 (Debian 12
# bookworm, glibc 2.36 like the builder) with git, gh, ca-certificates and Claude Code, because the daemon
# clones GitHub projects by running `git` (crates/micold-daemon/src/workspaces/repo_clone.rs), reads GitHub through
# `gh` (crates/micold-core/src/trackers/github.rs) and starts sessions with `claude` (#2190), none of which
# distroless has. It also holds the tools the autopilot scripts of a session call (jq, python3, uptime
# from procps, mise; #2247, the `session` rows of scripts/checks/image-binaries.list). Claude Code declares
# `engines: node >=22`, so Debian's own Node would not do.
# scripts/checks/image-smoke.sh checks every binary of scripts/checks/image-binaries.list is in it (#2126, FR-020).
# Placed before the orchestrator stage so a plain build still produces the orchestrator image.
FROM docker.io/library/node:24-bookworm-slim@sha256:f3690d9da7fcdea20facb2f14f08cbd0f6e442164d8b4bae44f11e850597b48f AS daemon
# Pinned, like packaging/sandbox/Containerfile: an upgrade is a deliberate edit.
ARG CLAUDE_CODE_VERSION=2.1.337
RUN apt-get update \
    && apt-get install -y --no-install-recommends git ca-certificates gh curl jq python3 procps \
       gcc libc6-dev make pkgconf \
    && rm -rf /var/lib/apt/lists/* \
    && npm install -g --omit=dev "@anthropic-ai/claude-code@${CLAUDE_CODE_VERSION}" \
    && npm cache clean --force
# `mise` (#2247): the autopilot's scripts run `mise run <task>`, and `cargo` comes through mise (a Rust
# toolchain its first run installs, linking with the gcc/libc6-dev/make/pkgconf above). The same pinned
# release and per-architecture SHA-256 as the basic image: this block mirrors packaging/basic/Containerfile and reads
# the same packaging/basic/mise.sha256 pin (its version is read from the file; a download that does not match fails
# the build). Not shared as a script: any file under packaging/basic changes BASIC_IMAGE_CONTENT_HASH.
ARG TARGETARCH
COPY packaging/basic/mise.sha256 /tmp/mise.sha256
RUN set -eu; \
    arch_name="${TARGETARCH:-$(dpkg --print-architecture)}"; \
    case "$arch_name" in \
      amd64) arch=x64 ;; \
      arm64) arch=arm64 ;; \
      *) echo "mise: no release for architecture '$arch_name'" >&2; exit 1 ;; \
    esac; \
    version="$(sed -n 's/^[0-9a-f]\{64\}  mise-v\(.*\)-linux-x64$/\1/p' /tmp/mise.sha256)"; \
    test -n "$version"; \
    file="mise-v${version}-linux-${arch}"; \
    cd /tmp; \
    curl --retry 5 --retry-all-errors --retry-delay 2 -fsSLo "$file" "https://github.com/jdx/mise/releases/download/v${version}/${file}"; \
    sha256sum -c --ignore-missing /tmp/mise.sha256; \
    test -f "$file"; \
    install -m 0755 "$file" /usr/local/bin/mise; \
    rm -f "$file" /tmp/mise.sha256
# The root is read-only and the version pinned above: Claude Code's own updater must not try.
ENV DISABLE_AUTOUPDATER=1
COPY --from=daemon-bin /micold-daemon /micold-daemon
USER 65532:65532
ENTRYPOINT ["/micold-daemon"]

# The fake GitHub (`--target fake-github`; scripts/local-stack/local-stack-kind.sh with MICOLD_LOCAL_FAKES=1 and
# scripts/e2e/e2e-kind.sh, #2126): tests only, never a release image. `git http-backend` serves clones.
FROM builder AS fake-github-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked -p micold-e2e --bin micold-fake-github \
    && install -m 0755 /build/target/release/micold-fake-github /micold-fake-github

FROM fake-github-build AS fake-github-compiled
FROM scratch AS fake-github-prebuilt
ARG PREBUILT_DIR
COPY ${PREBUILT_DIR}/micold-fake-github /micold-fake-github
FROM fake-github-${BIN_SOURCE} AS fake-github-bin

FROM docker.io/library/debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS fake-github
RUN apt-get update \
    && apt-get install -y --no-install-recommends git ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=fake-github-bin /micold-fake-github /micold-fake-github
USER 65532:65532
ENTRYPOINT ["/micold-fake-github"]

# The fake identity provider (`--target fake-idp`; scripts/e2e/e2e-kind.sh, #1733 M2, FR-024): GitHub-
# and Google-shaped sign-in for the `auth` suite. Tests only, never a release image.
FROM builder AS fake-idp-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked -p micold-e2e --bin micold-fake-idp \
    && install -m 0755 /build/target/release/micold-fake-idp /micold-fake-idp

FROM fake-idp-build AS fake-idp-compiled
FROM scratch AS fake-idp-prebuilt
ARG PREBUILT_DIR
COPY ${PREBUILT_DIR}/micold-fake-idp /micold-fake-idp
FROM fake-idp-${BIN_SOURCE} AS fake-idp-bin

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f AS fake-idp
COPY --from=fake-idp-bin /micold-fake-idp /micold-fake-idp
USER 65532:65532
ENTRYPOINT ["/micold-fake-idp"]

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=daemon-bin /micold-daemon /micold-daemon
USER 65532:65532
ENTRYPOINT ["/micold-daemon", "orchestrator"]
