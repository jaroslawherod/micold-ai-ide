# Run on one computer

`mise run local-stack` runs all of Micold in a local Kubernetes (kind) cluster.

## Before you start

You need `docker` or `podman`, plus `kind`, `kubectl`, `helm` and `helmfile`.
`mise run local-stack` fetches the last four. Set `MICOLD_CONTAINER_RUNTIME=podman` to use podman.
The computer needs about 9 CPUs and 30 GiB of memory to run one coordinator with six workers. With
less, everything still works, but a task that does not fit waits.

## Start

```sh
mise run local-stack
```

The first run takes several minutes. It creates a cluster named `micold-local` and prints:

- the web client: `http://127.0.0.1:8731`
- the API: `ws://127.0.0.1:8730/api/ws`

The command returns when the stack is up. The stack keeps running. Run the command again to rebuild and
restart it: your projects and sessions stay.

## Sign in

1. Open `http://127.0.0.1:8731` and choose **Sign in with Local orchestrator**. `mise run local-stack-link`
   prints a new one-time sign-in link.
2. Add a project and a GitHub token as in the [user guide](../user-guide/coordinators.md#before-the-first-one).
3. Sign Claude Code in, once per daemon:

   ```sh
   kubectl --context kind-micold-local -n micold get pods
   kubectl --context kind-micold-local -n micold exec -it pod/micold-<id> -c daemon -- claude auth login
   ```

Coordinator and worker pods have no shell to log in from. Give them a long-lived token: run
`claude setup-token`, save it in `~/.local/share/micold/local-stack/secrets/claude-token` (mode 600) and run
`mise run local-stack` again.

## Use it through an HTTPS address

To open the web client from another device, put a private HTTPS reverse proxy on this computer in front of
`http://127.0.0.1:8731` (the proxy must pass WebSocket upgrades), and name its address when you start:

```sh
MICOLD_LOCAL_PUBLIC_URL=https://myhost.example.net mise run local-stack
```

Give only the scheme, host and port: `https`, no path. Then:

- The web server forwards `/api/ws` and `/auth` to the orchestrator, so the browser needs that one address only.
- The orchestrator allows that origin, beside the loopback ones it already allowed. No other origin.
- `http://127.0.0.1:8731` still works. The API stays on loopback.

Set the variable on every start; a start without it removes the access. For a sign-in link with the public address:

```sh
MICOLD_LOCAL_PUBLIC_URL=https://myhost.example.net mise run local-stack-link
```

**Who can sign in.** Anyone who can reach the address and holds an unused sign-in link becomes the owner: they
can run agents with your tokens. A link works once, for ten minutes. Keep the proxy on a private network (a VPN,
for example), never on the open internet, and do not share a link or paste it where it is logged. A signed-in
browser stays signed in until you sign out.

## Check it is healthy

```sh
mise run doctor
```

It prints an `OK` or `PROBLEM` line for the pods, Claude Code, recent errors, daemons and GitHub access.

## Data, restart and removal

All state lives in `~/.local/share/micold/local-stack` (set `MICOLD_LOCAL_DATA_DIR` to move it). It
survives reboots and cluster deletion. The stack saves a database dump every 10 minutes and before
`local-stack-down`.

```sh
mise run local-stack-down    # delete the cluster, keep the data
mise run local-stack-reset   # delete the cluster and the data
```

Other options:

- `MICOLD_LOCAL_EPHEMERAL=1`: the command stays running and deletes the cluster on Ctrl+C.
- `MICOLD_LOCAL_API_PORT`, `MICOLD_LOCAL_WEB_PORT`: other ports (run `local-stack-down` first).
- `MICOLD_LOCAL_PUBLIC_URL`: [an HTTPS address](#use-it-through-an-https-address).

## Network limits for agents

Agent pods reach DNS, the orchestrator and public addresses on port 443, not your home network or each
other. To allow a service, or turn the limit off, write `network-policy.yaml` into the data directory:

```yaml
enabled: true          # false turns the limit off
exceptions:
  - cidr: 192.168.1.20/32
    ports: [443]
```

Run `mise run local-stack` to apply it. Each start prints the result:

| Line | It means |
|---|---|
| `network       daemon pods are restricted (checked)` | the limit works |
| `network       daemon pods are not restricted: turned off in <file>` | your file turned it off |
| `WARNING: daemon pods are not restricted: …` | the policy is missing or your file opens port 8080 |
| `WARNING: the network check did not work, so it is not known whether daemon pods are restricted: …` | try again |

```sh
mise run local-stack-policy   # check again at any time
```

The full rules are in
[limit coordinator and worker pods](kubernetes-install.md#limit-coordinator-and-worker-pods).

## Agent pod size

`kubectl --context kind-micold-local -n micold edit daemontemplate default` sets the CPU, memory and number
of agent pods. A pod over its memory limit is restarted and loses its sessions.

## Problems

- **Not online:** run `mise run doctor`.
- **`Not logged in`:** sign Claude Code in (above).
- **A port is in use:** the command names it. Stop that program or set other ports.
