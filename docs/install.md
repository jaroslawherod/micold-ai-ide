# Installing Micold AI IDE

This page describes release **{{MICOLD_VERSION}}**. Micold runs on Linux, in Kubernetes.

Pick one:

- **On one computer.** `mise run local-stack` makes a local cluster with everything in it:
  [run on one computer](admin-guide/local.md).
- **In your own cluster.** Install the Helm chart: [install in a cluster](admin-guide/kubernetes-install.md).

You need a checkout of the repository for both:

```sh
git clone --branch {{MICOLD_TAG}} https://github.com/jaroslawherod/micold-ai-ide.git
cd micold-ai-ide
mise trust
```

Then read the [user guide](user-guide/coordinators.md).
