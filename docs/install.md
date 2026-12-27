# Installing Micold AI IDE

This page describes release **{{MICOLD_VERSION}}**.

Linux is the only supported platform. macOS and Windows support was dropped in #1897, and the desktop
application with its `.deb` and `.rpm` packages was retired in #1959.

Micold runs in Kubernetes: the orchestrator, the web client and every daemon are pods.

- **On your computer**, `mise run local-stack` makes a kind cluster with all of it:
  [the web client and the local stack](user-guide/web-client.md).
- **In a cluster**, install the Helm chart:
  [Installing the orchestrator in a Kubernetes cluster](user-guide/kubernetes-install.md).
- **From a release that ran daemons outside Kubernetes**, read
  [Upgrading](user-guide/kubernetes-daemons.md#upgrading-from-the-removed-runtimes) first.

## Build from source

The images are built from source by the repository's Dockerfiles, so you do not need this to run Micold. To build
the daemon binary itself, for example to run `micold-daemon config check`, you need
[Rust](https://www.rust-lang.org/tools/install) (the version in `rust-toolchain.toml`, which `rustup`
installs for you) and `git`.

```console
$ git clone --branch {{MICOLD_TAG}} https://github.com/jaroslawherod/micold-ai-ide.git
$ cd micold-ai-ide
$ cargo build --release -p micold-orchestrator --bin micold-daemon
```

The daemon binary lands in `target-shared/release/` (the workspace redirects cargo's output there).
