# Running the session service in a Kubernetes cluster

Kubernetes is the only place a daemon (the session service) runs: each daemon is a pod with a volume of
its own, and it dials the orchestrator. On your own computer the cluster is the local stack, a kind
cluster that `mise run local-stack` makes ([web client](web-client.md)); elsewhere it is an install of the
Helm chart ([installing](kubernetes-install.md)).

There are three ways a daemon comes to exist:

| Daemon | Who makes the pod | Where to read on |
|---|---|---|
| The one [made by itself](provisioned-daemons.md#the-daemon-that-is-made-by-itself), and any that an owner adds with a request | The orchestrator | [Provisioned daemons](provisioned-daemons.md), and [Daemon templates](daemon-templates.md) for its size, image and sign-ins |
| A coordinator's, and one for each of its workers | The orchestrator | [Coordinators](coordinators.md#a-daemon-of-its-own) |
| One you run yourself | You, from the example StatefulSet | [Daemons you run yourself](kubernetes-install.md#daemons-you-run-yourself) |

Coming from a release that ran daemons in other ways, read [Upgrading](#upgrading-from-the-removed-runtimes)
first.

## The pod

- It runs as a non-root user with a read-only root filesystem (writable only on its volume and `/tmp`),
  no privilege escalation, all capabilities dropped and the runtime's default seccomp profile. It mounts
  no service account token.
- Nothing connects to it. The daemon dials the orchestrator over mutual TLS with a certificate it got
  by [enrolling](enrolling-daemons.md) at its first start.
- Its worktrees, clones, home directory, certificate and session records are on the volume, so they
  outlive the pod.
- Its log goes to the pod's standard error: `kubectl -n <namespace> logs <pod>`.

### Its configuration

The daemon reads one file, `daemon.toml` ([every key](daemon-configuration.md)). For a pod the
orchestrator makes, the file is in the Secret `micold-<id>-config`, and an init container copies it to
the volume at every start of the pod: a change you make to the copy inside the pod is lost at the next
start. The example StatefulSet writes the file in its own init container; to change a key, edit it there
and apply the StatefulSet again.

### A start script for a pod

The `[startup]` table of `daemon.toml` names a script the daemon runs before it serves
([what it does](daemon-configuration.md#what-the-start-script-does)). A pod the orchestrator makes has no
such table, and none can be set for it: install what its sessions need in
[an image of your own](#building-your-own-daemon-image). For a daemon you run yourself, mount the script (a
ConfigMap) and its `env_file` (a Secret), and add the table to the file the StatefulSet writes. The script
runs as the pod's user, never root. The request `get_startup` of the client API answers
with the script and how its last run went ([requests](enrolling-daemons.md#requests-to-the-client-api)).

## The image

The daemon's image holds the daemon and the programs it starts by name, `git` and `gh`, and the tools the
autopilot's scripts call in a session: `jq`, `python3`, `uptime` and `mise`. `cargo` is not in the image:
`mise` installs the Rust toolchain the first time a session runs `mise run` (that needs network access).

A smoke test checks the image: `scripts/checks/image-smoke.sh` runs `--version` for every program listed in
`scripts/checks/image-binaries.list` inside the image and fails naming the one that is missing, so an image
without `gh` is caught when it is built and not when someone lists issues. If you build your own
daemon image, run the same script against it.

A session that runs the autopilot (`scripts/autopilot/preflight.sh`) needs `git`, `gh`, `jq`, `python3`,
`uptime` and `mise` on its `PATH` (`cargo` comes through `mise`); the daemon image has them all. Where a
tool is missing, for example in an image of your own or on a host, the preflight stops with one line per
missing tool, each saying what needs it and how to install it, and nothing else that follows from it:

```
PREFLIGHT-FAILED this environment cannot run the flow, because:
  - missing tool jq: needed by scripts/autopilot/pr-state.sh to read PR state; install: apt-get install jq
  - missing tool uptime: needed by scripts/local-stack/local-stack-session-probe.sh to check the session image; install: apt-get install procps
```

Install the tools it names and run it again; it prints `PREFLIGHT-OK` when nothing is missing.

### Building your own daemon image

The published daemon image, `ghcr.io/jaroslawherod/micold-daemon:<version>`, holds the daemon, the AI
command-line tools, `mise`, `git`, `gh`, `curl`, `jq` and `python3`. It has no compiler and no
project-specific library. Use a release after 0.18.0: the 0.18.0 image and older ones cannot enrol with
the orchestrator, and lack `gh`, `jq`, `python3` and `mise`.

A project that declares its toolchain in a `mise.toml` gets it by setting the project's **Setup
command** (Settings › Project) to

```sh
mise trust && mise install
```

Each new worktree on the daemon then runs it before you build. The tools are not on a
session's `PATH` by themselves: run them through `mise exec --`, for example `mise exec -- cargo
build`, or through `mise run <task>`. Everything it
installs — Rust with its components, Node, uv, Go and the rest — lands in the pod's home, not in
the image, and needs no root. It stays there when the pod restarts, and every worktree on that
daemon shares it: a second worktree of the same project finds the toolchain already installed and
sets up in seconds. A project with no `mise.toml` can keep the same command; it installs nothing and
succeeds.

The published image carries no project's language toolchain (that is what `mise install` is for), and
no C compiler or development library: a crate that links PostgreSQL's `libpq`, OpenSSL or SQLite through
`pkg-config`, for example, does not build on it. A session does not run as root, so it cannot install
those into the system; [`micold-apt`](#system-packages-without-root) covers programs and libraries that
run without being installed, but not building against them. For such a project, build an image of your own `FROM` the published daemon
image with the packages it needs. A pod the orchestrator creates runs `/micold-daemon`, and the published
image keeps the daemon in `/usr/local/bin`, so link it. This one does that and adds a compiler,
`pkg-config` and `libpq`'s development files:

```dockerfile
FROM ghcr.io/jaroslawherod/micold-daemon:<version>
RUN apt-get update \
 && apt-get install -y --no-install-recommends build-essential pkg-config libpq-dev \
 && rm -rf /var/lib/apt/lists/*
RUN ln -s /usr/local/bin/micold-daemon /micold-daemon
```

Save it as `Containerfile` in an empty folder, put the version of your orchestrator in place of
`<version>`, and build it there with `docker build -t
my-project-image -f Containerfile .` or `podman build -t my-project-image -f Containerfile .`. Push it to
a registry your cluster pulls from and give that reference to the chart as `daemons.image`, or as
`daemonTemplates.<name>.image` for one template. The **Image** in the dialog is used only when the chart
sets `provisioner.backend: pod`; with the default, `crd`, the template's image wins. In a session there,
`pkg-config --libs libpq` prints `-lpq`. Each time you upgrade the orchestrator, change the version,
rebuild, and give the chart the new reference.

### System packages without root

A session that misses a program or a shared library can fetch it from Debian itself:

```sh
micold-apt install libglib2.0-0 tree
```

`micold-apt` downloads the packages and the dependencies the system lacks and unpacks them into
`~/.local/apt`, without root. Every session has that folder's programs at the end of its `PATH` and its
libraries on `LD_LIBRARY_PATH`, so what you unpack works at once. It is on the daemon's data volume:
later sessions use it, also after the pod restarts. Another daemon with its own volume unpacks its own.

| Command | What it does |
|---|---|
| `micold-apt install PACKAGE...` | Unpacks the packages, without recommended ones. The package index is fetched when it is more than a day old. |
| `micold-apt update` | Fetches the package index again. |
| `micold-apt list` | Lists what was unpacked, with versions. |
| `rm -rf ~/.local/apt` | Removes everything. |

Limits:

- No package scripts run. A package that has to be configured (alternatives such as `vi`, generated
  caches, users, services) belongs in an image of your own, see above.
- Only programs and shared libraries are found. Headers and `pkg-config` files are unpacked but not
  searched, so to build against a library use an image of your own.
- A package the image already has is kept as it is, also when a newer one is asked for.
- Unpacked packages do not get the image's security updates: run `micold-apt update` and install them again.
- The pod needs to reach the Debian mirrors on port 443.

The command exists on Linux daemons that have `apt-get`, which the published images do.

## Sessions outlive the client

Sessions and terminals run in the pod, so closing the browser or losing the network does not stop them.
When you open the web client again, they are shown running, with the output they produced while you were
away. When the pod itself is replaced, the daemon starts again on the same volume and resumes the sessions
that were running ([what a restart does](../daemon.md#interrupted-resumable-sessions-after-any-service-restart)).

### Conversations of a replaced daemon

A daemon that starts again, or a project you add back, finds the Claude Code conversations recorded
on the pod's volume and lists each as a Claude session in Auto mode, like a session you started
yourself: your next prompt continues that conversation. Conversations of the other AI CLIs that
cannot run this way stay terminal sessions. A session already listed is not changed. When Claude
Code cannot start in Auto, the session says so and runs in its default mode.

Each session also has a small record file under `sessions/` on the daemon's volume (owner-only,
replaced atomically, holding no token). A restarted daemon restores them first, so a session comes
back with its own id, model, effort, permission mode, main flag and unread mark, also one you never
prompted, and in Plan mode it stays in Plan mode rather than becoming Auto. A conversation with no
record is recovered as above. A record whose project folder is gone is kept and not listed. The
daemon takes `daemon.lock` in its data directory before it reads them, so a daemon that is still
shutting down cannot overwrite what its replacement wrote.

**Restart** on a task that a daemon restart interrupted opens a Claude session the same way (not a
terminal) and hands the task a fresh token.

## When it does not start

- A daemon you added shows the step that failed and its cause on its row:
  [When a start fails](provisioned-daemons.md#when-a-start-fails).
- A pod that restarts in a loop, with exit status 2 and `unsupported runtime` or `unsupported config` in its
  log, refused its configuration:
  [When the daemon refuses to start](daemon-configuration.md#when-the-daemon-refuses-to-start).

## Upgrading from the removed runtimes

Up to 0.18.0 a daemon could also run outside Kubernetes, and builds of `main` after it could run daemons
beside the orchestrator. Those ways are gone, and a pod replaces each of them:

| Removed | What an existing install sees | Use instead |
|---|---|---|
| A daemon started on your own computer | `micold-daemon` exits with status 2 and `unsupported runtime` when its `daemon.toml` has another `kind` than `kubernetes`, or when there is no file | The [local stack](web-client.md), whose daemon is [made by itself](provisioned-daemons.md#the-daemon-that-is-made-by-itself) |
| The container sandbox (docker or podman) | The same refusal. A `settings.json` that still has its keys (`sandbox`, `container_name`, the image) is refused with `unsupported config` | The local stack or a chart install; the pod is the isolation |
| A daemon on another machine over SSH, with `host:path` projects | Nothing connects over SSH any more. The subcommands `remote bridge`, `status`, `stop`, `prune`, `prepare-link` and `hold-link` are gone | A [daemon you run yourself](kubernetes-install.md#daemons-you-run-yourself), or a chart install in that machine's cluster |
| Pods the desktop application made from your kubeconfig | Micold no longer manages them. They keep running until you delete them | A [provisioned daemon](provisioned-daemons.md) |
| The chart's own daemons, `daemons.mode: sidecar` and `pod` | `helm upgrade` fails the values check while `daemons.mode`, `daemons.count` or another [removed value](kubernetes-install.md#daemons-in-pods-of-their-own) is set | Provisioned daemons |

A daemon saved for a removed runtime is never started. Its entry leaves the list by itself when the orchestrator has not seen it
for [30 days](enrolling-daemons.md#daemons-that-are-gone-for-30-days), or at once with the request `forget_daemon`.

**Nothing is copied from an old daemon to a new pod.** Before you upgrade, push the commits you want to keep;
the pod clones your projects from their remote.

To upgrade an installation:

1. Push your work, and take a backup of the orchestrator's database
   ([Back up and restore](orchestrator-storage.md#back-up-and-restore)).
2. Take the removed `daemons` values out of your values file, and set what provisioning needs
   ([the prerequisites](daemon-templates.md#install-and-upgrade)):
   - `state.mode: postgres`, `orchestrator.enroll.enabled: true` and `link.enabled: true`;
   - for the default backend, `crd`: `listener.enabled: true` (the default); the orchestrator's CA in a Secret,
     named by `orchestrator.ca.secret` or `listener.caSecret`; and `daemons.image`, or an `image` on every
     template.

   Set `provisioner.enabled: true` too. The upgrade then fails and names the first one that is missing; left
   unset, the chart only skips provisioning and says so in the install notes.
3. Set `daemons.image`, and any `daemonTemplates.<name>.image`, to a daemon image of the new version: the chart
   does not change an image you named, so the daemons would stay on the old one. Apply the CRDs, then
   upgrade the chart ([Upgrade](kubernetes-install.md#upgrade)). Expect **one restart of every
   daemon pod** the listener runs, one after another: this release gives each pod `LANG=C.UTF-8`, which makes it a
   new pod on the same volume. Sessions that were running are interrupted and resumed. A template that sets
   `LANG` in its `env` keeps its value.
4. If a daemon then stops with `unsupported config`, run `micold-daemon config --migrate` on its `settings.json`.
   Do this **after** the upgrade, not before: the previous release writes the retired keys back each time it saves.
   The steps for a pod are in [When the daemon refuses to
   start](daemon-configuration.md#when-the-daemon-refuses-to-start).
5. The orchestrator makes the first daemon by itself. For each further one you had, send
   `add_provisioned_daemon` ([Adding one](provisioned-daemons.md#adding-one)). Then add your projects to them.
6. Delete what the old daemons left: the sandbox's containers and images; the pods, volume claims and Secrets
   the desktop application made (label `app.kubernetes.io/managed-by=micold-ai-ide`; the orchestrator's own
   objects carry the value `micold`); the claims of the chart's StatefulSet `<release>-daemon`; and the
   `daemon-<n>` directories the sidecars kept on the orchestrator's data volume.
