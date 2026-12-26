# Running the session service in a Kubernetes cluster

A daemon can run as a pod in a Kubernetes cluster you already have access to, and your worktrees
bound to it run their sessions there. Micold reads your own kubeconfig, stores no cluster
credential, and needs neither `kubectl`, a registry nor a local container runtime.

## Adding one

1. Open **Settings > Daemons** and choose **Add daemon**.
2. Name it, and set **Runs in** to **Kubernetes**.
3. The form groups the rest in sections: **Connection** (open first), **Image**, **Credentials**,
   **Resources** and **Placement and storage**; only one section is
   open at a time, so opening one closes the one that was open, and a section with an error opens
   itself and stays open. A closed
   section shows a one-line summary of its settings, and a `*` after its title when a required field
   inside it is empty. In **Connection**, choose the **Context** from the **Context from your
   kubeconfig** select above the **Context** field (it appears when the kubeconfig lists contexts;
   you can still type a context in **Context**) and enter the **Namespace**. Everything else about reaching the cluster comes from the kubeconfig. Micold does
   not create namespaces.
4. In **Image**, tick the **AI CLIs installed in the pod when it starts**; in **Credentials**, tick
   any credentials the pod may use (see [Allowed credentials](#allowed-credentials)).
5. Save, then choose **Start** on its row.

If no kubeconfig is found the form says so instead of listing contexts.

## Letting the orchestrator create pods

The sections below describe a daemon you add from your own computer with your own kubeconfig. On a
deployment installed with the Helm chart, the orchestrator can instead create the pods itself:

```sh
helm upgrade --install micold deploy/helm/micold --set state.mode=postgres \
  --set orchestrator.enroll.enabled=true --set link.enabled=true \
  --set link.tls.secret=<link-tls> --set orchestrator.ca.secret=<ca> \
  --set provisioner.enabled=true --set provisioner.namespace=sessions
```

- `provisioner.enabled` is `true` by default and the default backend is `crd`: the orchestrator
  creates a `DaemonInstance` and the daemon listener makes the pod
  ([daemon-templates.md](daemon-templates.md)). `provisioner.enabled=false` creates no
  ServiceAccount, Role or RoleBinding for it, and the orchestrator pod mounts no Kubernetes token.
- It needs `state.mode=postgres`, the enrollment listener (`orchestrator.enroll.enabled`) and the link
  listener (`link.enabled`, with its TLS Secret and the CA Secret). The `crd` backend's listener also
  needs a CA Secret with a `ca.crt` key that it trusts on the enroll Service: `orchestrator.ca.secret`,
  or `listener.caSecret` to name another. Without these, a default install renders no provisioner
  objects and warns in its notes; an explicit `provisioner.enabled=true` refuses to render.
- `provisioner.namespace` is the one namespace pods are created in (empty: the release namespace).
  `provisioner.advertiseUrl` is the in-cluster URL the daemons dial (empty: left to the orchestrator).
- The `Role` lives in that namespace only: `pods` and `persistentvolumeclaims` (`create`, `get`,
  `list`, `delete`) and `secrets` (those and `update`). No `ClusterRole`; the cluster refuses the
  credentials anywhere else, so a `get pods` in `kube-system` is denied.
- The chart's example StatefulSet of standing daemons needs no Kubernetes access and gets none.
- The chart always passes the orchestrator the sessions namespace and the URL the daemons dial
  (the link Service's in-cluster URL when `provisioner.advertiseUrl` is empty); a start then creates
  the pod, its volume and its configuration there. Steps, objects and failure causes:
  [provisioned-daemons.md](provisioned-daemons.md). Stop and Remove are not supported yet.
- Limitation: the chart's network policy does not yet allow the orchestrator's egress to the API
  server; on a cluster that enforces one, add it.

## The image

**Image** empty uses the app's basic image: an SSH server, a POSIX shell and the tools for
installing the AI CLIs, running as a non-root user, with no daemon and no credential inside. The
client pulls the build it was released against (`ghcr.io/jaroslawherod/micold-basic`, pinned by
content hash), so the image never has to match the app's version.

You can give your own image. It must provide the same: an SSH server listening on port 2222 of the
pod's loopback, a POSIX shell, what installing the AI CLIs needs, a non-root user, and no daemon or
credential. An image that does not is reported on start (see [When it does not
start](#when-it-does-not-start)). A private image needs **the registry credentials** allowed.

The daemon image of the orchestrator's chart (`packaging/orchestrator/Dockerfile`, `--target daemon`) is not the
basic image: it runs the daemon itself and holds the programs the daemon starts by name, `git` and
`gh`, and the tools the autopilot's scripts call in a session: `jq`, `python3`, `uptime` and `mise`.
`cargo` is not in the image: `mise` installs the Rust toolchain the first time a session runs
`mise run` (that needs network access).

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
  - missing tool jq: needed by scripts/autopilot/supervisor.sh to read PR state; install: apt-get install jq
  - missing tool uptime: needed by scripts/local-stack/local-stack-session-probe.sh to check the session image; install: apt-get install procps
```

Install the tools it names and run it again; it prints `PREFLIGHT-OK` when nothing is missing.

### Building projects in the basic image

The basic image carries what a project's build needs underneath its own toolchain, and nothing
project-specific:

- `mise`, at a version the image pins, in `/usr/local/bin/mise`;
- a C and C++ compiler (`cc`, `gcc`, `c++`, `g++`), `make`, `ar` and the C library headers, so a
  Rust build script or a native npm or Python package compiles its C code;
- `pkg-config`, which finds the libraries the image (or an image built `FROM` it) installs;
- `python3`, `git`, `gh`, `curl`, `wget`, `jq` and `rg` (ripgrep);
- the X11/Wayland development libraries this repository's own tests link (`libx11-dev`,
  `libxcursor-dev`, `libxrandr-dev`, `libxi-dev`, `libxkbcommon-dev`, `libwayland-dev`).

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

The basic image does not carry any project's language toolchain (that is what `mise install` is
for), nor system libraries beyond the ones above: a crate that links PostgreSQL's `libpq`, OpenSSL
or SQLite through `pkg-config`, for example, does not build on it as it is. A session cannot install
those itself either, because it does not run as root. For such a project, build an image of your
own `FROM` the basic image with the packages it needs. A pod the orchestrator creates runs
`/micold-daemon` from its image, so copy it in from the published daemon image. This one does that
and adds `libpq`'s development files:

```dockerfile
FROM ghcr.io/jaroslawherod/micold-basic:97e0b963519fe8d8
RUN apt-get update \
 && apt-get install -y --no-install-recommends libpq-dev \
 && rm -rf /var/lib/apt/lists/*
COPY --from=ghcr.io/jaroslawherod/micold-daemon:0.18.0 /usr/local/bin/micold-daemon /micold-daemon
```

Save it as `Containerfile` in an empty folder, and build it there with `docker build -t
my-project-image -f Containerfile .` or `podman build -t my-project-image -f Containerfile .`. Push it to
a registry your cluster pulls from and give that reference as the daemon's image. In a session there,
`pkg-config --libs libpq` prints `-lpq`, and the setup command above works as on the basic image.
Keep the `FROM` line on the tag this page names, and change `0.18.0` to the version of your
orchestrator, then rebuild, each time you upgrade it.

## What happens when it starts

The row shows **Starting** and, under it, the step it is in: checking the kubeconfig and your
permissions, the volume, the secrets, the pod, scheduling, pulling the image, opening the tunnel,
copying the daemon, installing the AI CLIs and connecting.

- The client copies its own daemon build into the volume, so the pod always runs the daemon of the
  app you use.
- It installs the AI CLIs you ticked (`claude`, `copilot`, `pi`), each at the version this build
  pins, skipping one already installed. The output appears live in the daemon's **Logs**, with a
  **Cancel** button; a start that is cancelled fails with `start cancelled`.
- Pulling the image and installing are each bounded to 15 minutes; every other step to 120 seconds.
  Nothing waits indefinitely.
- A CLI you add later is installed on the next start. One you remove is no longer offered for new
  sessions; its running sessions continue and its files stay on the volume until Remove.

A start that fails removes what that attempt created and shows the reason on the row; nothing is
retried until you choose **Start** or **Reconnect**.

## What is created in the namespace

Everything is labelled `app.kubernetes.io/managed-by=micold-ai-ide` and `micold.dev/daemon=<key>`.

| Object | Name | Kept until |
|---|---|---|
| Pod | `micold-<name>-<key>` | Stop or Remove |
| Volume claim (your worktrees, the daemon, the AI CLIs) | `micold-<name>-<key>-data` | Remove |
| Secret, SSH access (the pod's host key and your computer's public key) | `micold-<name>-<key>-ssh-access` | Remove |
| Config map, the daemon's `daemon.toml` | `micold-<name>-<key>-config` | Remove |
| Secret, the start script's `env_file` and your sanitized git configuration (only while there is one) | `micold-<name>-<key>-startup` | the next start after neither is left, or Remove |
| One secret per allowed credential | `...-signin-<cli>`, `...-pull` | the next start after you withdraw it, or Remove |

**No Service, Ingress, network policy, service account, role or namespace is created.** Micold
reaches the pod only through the Kubernetes API's port-forward, so nothing is exposed in the cluster
or on your computer beyond loopback. Your private key stays on your computer, readable by you only.
A resource of the same name that Micold did not create is never touched: start fails and names it.

Your account needs to create pods, volume claims, secrets and config maps, update secrets and config
maps, delete pods and use `pods/portforward` in the namespace. A missing permission is refused before anything is created.

## The pod's security settings

The pod runs as a non-root user with a read-only root filesystem (writable only on the volume and
`/tmp`), privilege escalation disabled, all capabilities dropped and the runtime's default seccomp
profile. It does not mount a service account token. Its SSH server listens on loopback only, accepts
only the key in the access secret, and refuses passwords, root login and any forwarding but the
daemon's own.

## The daemon's configuration

The daemon in the pod reads one file, `/run/micold/config/daemon.toml`, which Micold writes from
Settings into the config map `micold-<name>-<key>-config` at every start (it replaces the file only
when it changed). The config map is mounted as a read-only directory, never as a single file, so
the kubelet can update it in place; a session cannot write under `/run/micold/config` or
`/run/micold/secrets`. The pod's environment is `HOME`, `TMPDIR`, `LANG=C.UTF-8` and, when Settings
has a time zone, `TZ`: no `MICOLD_*` variable. `kubectl get pod <pod> -o yaml` shows exactly that. The old start-up variables are ignored, with one warning in the daemon's log naming the key that replaces each: `MICOLD_HOME` is `daemon.home`, `MICOLD_IMAGE_REFERENCE` is `daemon.image`, `MICOLD_LISTEN_ADDR` is `listen.tcp`, `MICOLD_IDLE_STOP` is `daemon.idle_stop`, `MICOLD_LOG` is `daemon.log`, `MICOLD_REPOS_ROOT` is `storage.clone_root`, `MICOLD_DATA_DIR` is `daemon.data_dir` and `MICOLD_TOKEN_PATH` is `auth.client_token_file`. The image sets none of them.
The daemon sets its own `TZ` from the file, so a changed time zone reaches new sessions with the
file; the pod's own `TZ` changes when the pod is next recreated. A pod has no `[listen]` table: the
client reaches it through the SSH server's bridge.

The daemon notices a changed file within about 5 seconds of the file changing in the pod, but the
kubelet copies a changed config map or secret into a running pod on its own schedule first
(its sync period, up to about a minute by default). A change you make in Settings reaches the config map at the next start; a pod that
was made before the config map existed is recreated at that start without asking (its volume is
kept).

## A start script for a pod

A Kubernetes daemon can run a start script before it serves, set in **Settings → Daemons → Start
script** ([all the keys](daemon-configuration.md#setting-it-up-in-settings-and-how-it-reaches-the-daemon)).
At every start the application puts the script in the pod's config map beside `daemon.toml`
(`startup.sh`) and the `env_file` in a secret named `micold-<name>-<key>-startup`, mounted
read-only at `/run/micold/secrets/startup`; `daemon.toml` names them at
`/run/micold/config/startup.sh` and `/run/micold/secrets/startup/startup.env`. Neither the script
text nor a secret is in `daemon.toml`. Remove deletes the secret with the rest. The script text is in the config map, which anyone who can read config maps in the namespace can read: put secret values in the `env_file`, not in the script. A script or `env_file` over 512 KiB is refused.

- **It runs as the pod's user, never root,** with the pod's home on the volume, so a tool the script
  installs under `~/.local` is still there after the pod is recreated.
- **A refused start is visible.** The daemon's error state shows the exit status and the last 200
  lines of the script's output; the whole output is in the daemon log under the `startup` target.
  A script or `env_file` the application cannot read, or that is not text, stops the start and the
  row names the file.
- **A change applies after a restart.** The kubelet copies a changed script into a running pod, but
  the daemon runs it at its next start, and Settings says "Restart to apply". A pod made before
  this existed is recreated at the next start without asking.

## Allowed credentials

**Nothing reaches the pod unless it is ticked.** Each tick becomes a secret in the namespace,
mounted read-only, and never goes into the image. Your git configuration is not one of them: the pod
gets a sanitized copy (no credential helpers, tokens embedded in URLs, extra HTTP headers, includes,
or a custom SSH or askpass command) as the file `gitconfig` of the startup secret, named by
`[git] config_file`.

- **the sign-in** of each AI CLI (Claude Code, GitHub Copilot, Pi Coding Agent), at the path that
  CLI reads under its home;
- **the registry credentials**, with its **Registry credentials file**, as an image-pull secret.

A ticked credential whose file is missing fails the start (`<credential> is allowed but <path> does
not exist`). Unticking one deletes its secret on the next start.

A credential that changes on your computer reaches the pod when the application updates its secret
(at the next start). The kubelet then copies the new file into the mounted directory on its own
schedule (up to about a minute by default; the cluster test
`kube_real_the_pod_reads_its_configuration_from_the_config_map` prints the delay it saw); the
daemon's own 5-second check comes after that.

The **git credentials** and **SSH key** items were removed: they handed the pod your whole git
identity. A daemon that had them ticked keeps working without them; its entry in the daemon list
shows a one-time notice, with a **Dismiss** button, and the old secrets (`<name>-git-credentials`
and `<name>-git-ssh`) are deleted on the next start or remove. A pod that had either item is
recreated on the next start, without asking to keep it.

### GitHub tokens in the pod

A pod receives none of your GitHub tokens unless you turn on the
daemon's **GitHub tokens** opt-in, which is off for every daemon. A delivered token is stored in a
Kubernetes Secret: **anyone who can read Secrets in the namespace, and anyone who can read the
cluster's etcd, can read the token.** Turn it on only for a namespace you trust with it.

To turn it on, open the daemon in **Settings → Daemons**, expand **Credentials** and tick **GitHub
tokens (stored in a Kubernetes Secret: anyone who can read Secrets in the namespace, and etcd, can
read them)**; untick it to turn it off. It is saved with the daemon's other settings and applies at
the daemon's next start. (The same switch is `"github_tokens": true` in the daemon's `runtime`
object in `settings.json`; see Where settings are stored.)

With it on, each start sends the pod only the tokens that can be for its projects: a token whose
**Repositories** filter names the repository (`owner/repo` or `owner/*`) of one of the daemon's
saved projects, and a token with no filter, whose reach the application cannot see, so it may not
reach the project. A daemon with no saved project with a GitHub remote receives none, and a project
you add to a running pod does not count. The tokens go into the pod's `<name>-startup` Secret, the
same one that holds the start script's `env_file`, and the pod's daemon configuration names their
files; the token's value is never in the configuration, in the pod's specification, in a session's
environment or in the application's log. A start whose token file cannot be sent (it cannot be read,
is empty, is not text, is too large, or on Linux and macOS is readable by other users) fails before
anything is created, naming the token. So does a start whose tokens, start-script `env_file`,
session files and git configuration together pass the 1 MiB a Kubernetes Secret holds.

The set is replaced at each start: a token you replaced is sent again, and a token you deleted in
Settings, or whose filter no longer names a project, is taken out of the Secret. Deleting or
removing the daemon removes the Secret with the pod's other secrets. Without a token for the
project's repository the pod cannot push. With one, the pod pushes and pulls with it over HTTPS,
with no SSH key (an SSH remote is rewritten to HTTPS inside the pod). The application never renews
the token: you paste a new one before it expires, and a token that leaks from the pod or the Secret
stays valid until it expires or you delete it on GitHub.

## The form

| Field | Meaning |
|---|---|
| **Context** | A context from your kubeconfig. |
| **Namespace** | Where the pod, volume and secrets go. It must exist. |
| **Image** | Empty uses the default SSH image. |
| **AI CLIs installed in the pod when it starts** | Claude Code, GitHub Copilot, Pi Coding Agent; by default the providers enabled in Settings. |
| **CPU request**, **CPU limit** | Cores, e.g. 0.5 or 2. Empty reserves or limits none. |
| **Memory request**, **Memory limit** | Mebibytes. Empty reserves or limits none. |
| **Node selector** | One `key=value` per line. |
| **Tolerations** | One per line. |
| **Volume size** | Kubernetes form, e.g. `20Gi`. Applies only to a new volume. |
| **Storage class** | Empty uses the cluster default. |
| **Allowed credentials** | See above. |

## Edits apply on the next start

Saving the form of a running daemon shows "applies on next start"; the running pod is not changed.
The volume size is read only when the volume is created: on a daemon started before, the field says
so, and a new size takes effect after **Remove**.

When **Start** finds the pod running with settings that differ from the saved ones, it asks:

> The running pod differs from the settings (<fields>). Recreate it? Its <n> running session(s)
> will end; the volume is kept.

**Recreate pod** deletes the pod and creates it again with the saved settings. **Keep running pod**
continues with the pod unchanged. Micold never recreates a pod on its own.

## Worktrees on a Kubernetes daemon

When you create a worktree that runs on a Kubernetes daemon, the pod has no copy of your project, so
Micold asks the daemon to clone the project's git remote (`origin`, or the only remote) onto its
volume, under `/data/repos`, and creates the worktree there. The form says "Cloning <project>" while
it runs. The worktree appears under the daemon's name with its in-pod path, and survives the pod
being deleted, because the clone is on the volume. Creating a second worktree of the same project
fetches the existing clone instead of cloning again.

- A project with no git remote is refused: "<project> has no git remote; a Kubernetes daemon clones
  from it". With several remotes and none called `origin`, the refusal names them.
- Commits you have not pushed stay on your computer; the pod sees only what the remote holds.
- A remote that needs a credential the pod cannot be given stops the create with "cloning <url>
  needs a credential"; git credentials and SSH keys are no longer allowed (see Allowed
  credentials). A full volume stops it with "the volume of <daemon> is full". Nothing
  half-cloned is left behind.

## Stop, Remove and Forget locally

- **Stop** deletes the pod and keeps the volume, so worktrees survive. It asks first when sessions
  are running ("Stop <name>? <n> running session(s) will end. Worktrees on its volume are kept.").
  **Start** creates a new pod on the same volume.
- **Remove** deletes the pod, the volume with its worktrees, the config map, the secrets and this computer's key,
  after a confirmation that names each of them and the cluster, namespace and counts of bound
  worktrees.
- **Forget locally** only drops the entry and this computer's key. It is offered when Remove cannot
  reach the cluster; the pod, volume, config map and secrets stay in the cluster, and your key stays authorized
  in the access secret until they are deleted.

## Logs

Choose **Logs** on the row for the last 200 lines of the pod's log, fetched when you ask, and for
the output of the daemon copy and AI CLI installs while a start runs. Recent errors are listed
under the row.

## Sessions outlive the client

Sessions and terminals run in the pod, so closing Micold or losing the network does not stop them.
When you open Micold again, or the network returns, the daemon reconnects to the same pod and its
sessions are shown running, with the output they produced while you were away. Reconnecting never
creates a second pod or a duplicate session.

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

## When the connection drops

The row shows **Reconnecting**
while Micold retries (after 1, 2, 4, 8, then every 15 seconds), and its sessions show
`disconnected`. Choose **Stop** on the attempt to give up; the row then shows **Unreachable**, and
**Reconnect** on it dials the pod again with the first delay. If the cluster cannot say whether the
pod is there (a timeout or a server error), the row stays **Reconnecting** and Micold keeps trying.

## When the pod is gone

If the pod was deleted, evicted or lost with its node while you were away, the row says
**Stopped** with the reason, and the sessions that were running show `lost to daemon <name>`:

| Text | Meaning |
|---|---|
| `stopped: the pod was deleted` | Someone deleted the pod, or it is being deleted. |
| `stopped: the pod was evicted: <message>` | The cluster evicted it; the message is the kubelet's. |
| `stopped: the pod's node <node> was lost` | The node it ran on is gone or does not answer. |

Micold does not recreate the pod by itself. Choose **Start**: a new pod is created on the kept
volume and every worktree is still there. If someone else removed the daemon meanwhile (pod and
volume), Start creates a new, empty volume and pod, and its worktrees are gone.

## When it does not start

| Text | What to do |
|---|---|
| `no kubeconfig found; looked in <paths>` | Create or point `KUBECONFIG` at your kubeconfig. |
| `context <context> is not in the kubeconfig (<paths>)` | Pick a context that exists. |
| `cannot reach the cluster of <context> at <server>: <error>` | Check the network, VPN and the cluster address. |
| `the kubeconfig's credential plugin <command> failed: <error> (searched <path>)` | Fix or install the plugin the kubeconfig names. |
| `namespace <ns> does not exist; Micold does not create namespaces` | Create the namespace, or choose another. |
| `not allowed to <verb> <resource> in <ns>` | Ask for the permission named, e.g. `create pods/portforward`. |
| `the cluster cannot pull <image>: <message>` | Check the image name, and allow the registry credentials for a private one. |
| `no node can run the pod: <scheduler message>` | Relax the node selector or resources, or add tolerations. |
| `volume <pvc> is not bound: <message>` | Check the storage class and the volume size. |
| `a <kind> named <name> already exists in <namespace> and was not created by Micold; rename the daemon or remove it` | Rename the daemon or delete the object. |
| `<credential> is allowed but <path> does not exist` | Fix the path or untick it. |
| `<image> does not provide the SSH server Micold needs: <missing>` | Use an image that follows [the image's contract](#the-image). |
| `the SSH host key of <pod> does not match the one in its access secret; refusing to connect` | Something changed the pod or secret; Remove and add the daemon again. |
| `<phase> did not finish within <bound>` | Look at the cluster's events for that step. |
| `pod <pod> was not gone within 120 s` | The cluster is slow to delete it; try Stop again. |
| `start cancelled` | You cancelled; choose Start. |
| `the cluster answered <status>: <message>` | The cluster's own error. |
| `Kubernetes daemons need the shared SSH image (#806), which this build does not include` | This build cannot start Kubernetes daemons. |

A daemon that exits with status 2 and logs `unsupported runtime` or `unsupported config` refused its
configuration: see [When the daemon refuses to start](daemon-configuration.md#when-the-daemon-refuses-to-start).

A copy, start or install failure names the step and, for an AI CLI, the CLI and its error.

## Your other daemons are not affected

A Kubernetes daemon that is starting, failing or unreachable never changes another daemon, its
worktrees or its sessions.
