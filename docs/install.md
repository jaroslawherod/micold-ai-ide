# Installing Micold AI IDE

This page describes release **{{MICOLD_VERSION}}**. Micold runs on Linux, in Kubernetes.

Pick one:

- **On your computer** (recommended). `mise run local-stack` makes a local Kubernetes cluster with
  everything in it: [run Micold on your computer](user-guide/web-client.md).
- **In your own cluster.** Install the Helm chart:
  [install in a cluster](user-guide/kubernetes-install.md).

You need a checkout of the repository for both:

```sh
git clone --branch {{MICOLD_TAG}} https://github.com/jaroslawherod/micold-ai-ide.git
cd micold-ai-ide
mise trust
```

The container images are built from the repository, or pulled by the chart from the release. To build the
daemon binary yourself (for example for `micold-daemon config check`), install
[Rust](https://www.rust-lang.org/tools/install) and run
`cargo build --release -p micold-orchestrator --bin micold-daemon`. The binary lands in
`target-shared/release/`.
