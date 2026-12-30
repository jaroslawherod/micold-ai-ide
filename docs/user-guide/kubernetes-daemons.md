# Running daemons in Kubernetes

A **daemon** is the service that runs your sessions. It runs in a pod. The orchestrator makes daemon pods
for you: one for your own sessions (made by itself on a new install), one for each coordinator and one for
each worker. The daemon keeps running when you close the browser, and resumes its sessions when its pod is
replaced.

## The image

The published image is `ghcr.io/jaroslawherod/micold-daemon:<version>`. It holds the daemon, the AI CLIs,
`git`, `gh`, `curl`, `jq`, `python3` and `mise`. It has no compiler and no project libraries. Use a release
after 0.18.0.

A project that declares its tools in `mise.toml` gets them by setting its **Setup command** (Settings ›
Projects) to:

```sh
mise trust && mise install
```

The tools are kept on the daemon's volume and shared by its worktrees. Run them with `mise exec --` or
`mise run`.

### Building your own daemon image

For system libraries a build needs, extend the published image:

```dockerfile
FROM ghcr.io/jaroslawherod/micold-daemon:<version>
RUN apt-get update \
 && apt-get install -y --no-install-recommends build-essential pkg-config libpq-dev \
 && rm -rf /var/lib/apt/lists/*
RUN ln -s /usr/local/bin/micold-daemon /micold-daemon
```

Build it with `docker build` or `podman build`, push it to a registry your cluster pulls from, and give it
to the chart as `daemons.image` (or `daemonTemplates.<name>.image`). Rebuild it on each upgrade.

### System packages without root

A session can fetch a missing program or shared library itself:

```sh
micold-apt install libglib2.0-0 tree
micold-apt list
```

It unpacks into `~/.local/apt` on the daemon's volume. It runs no package scripts and does not help to build
against libraries (use an image of your own for that).

## Size and limits

The `DaemonTemplate` objects of the chart set CPU, memory, volume and how many pods may run
(`maxInstances`). A project can ask for more memory or CPU for its workers; you confirm it in the web
client. A pod that passes its memory limit is restarted and loses its running sessions.

## Daemons you run yourself

`deploy/examples/daemon-statefulset.yaml` runs daemons apart from the chart. See
[daemons you run yourself](kubernetes-install.md#daemons-you-run-yourself). Their configuration is
[here](daemon-configuration.md).

## Problems

- A pod that restarts in a loop with `unsupported runtime` or `unsupported config` in its log refused its
  configuration: [when the daemon refuses to start](daemon-configuration.md#when-the-daemon-refuses-to-start).
- `micold-daemon` shows as **Needs update** in the web client: give it the image of the orchestrator's
  version.
- A daemon that the orchestrator has not seen for 30 days leaves the list; its volume stays.
