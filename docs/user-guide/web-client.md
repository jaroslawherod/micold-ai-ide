# Run Micold on your computer

This page takes you from an empty computer to a first session.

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

## Your first session

1. Open `http://127.0.0.1:8731` and choose **Sign in with Local orchestrator**. `mise run local-stack-link`
   prints a new one-time sign-in link if you need one.
2. Choose **Add project**. Paste a GitHub URL (`https://github.com/owner/repo`), or use **Path on the
   daemon** for a repository the daemon already has. The daemon is made for you; give it a moment to come
   online. A private repository needs a GitHub token (see [Settings](#settings)).
3. Sign Claude Code in, once per daemon. Find the pod and log in:

   ```sh
   kubectl --context kind-micold-local -n micold get pods
   kubectl --context kind-micold-local -n micold exec -it pod/micold-<id> -c daemon -- claude auth login
   ```

4. On the project row, choose **New worktree**: a new branch, an existing branch, or a GitHub issue.
5. On the worktree row, choose **New session in** (the plus). Pick the agent (or **Terminal**), add an
   optional first prompt and press **Start**.

Coordinator and worker pods have no shell for you to log in from. Give them a long-lived token: run
`claude setup-token`, save the token in `~/.local/share/micold/local-stack/secrets/claude-token` (mode 600)
and run `mise run local-stack` again.

## Working with sessions

- A terminal session shows a live terminal. Paste with Ctrl+V or Ctrl+Shift+V. Links open in a new tab.
  **Side by side** (top bar) shows two terminals.
- A structured session shows messages and tool cards. You pick its permission mode when you start it.
- Closing the browser does not stop a session. Reopen the page to reconnect. The daemon keeps the last
  4 MiB of each terminal's output.
- **Needs you** marks a session that waits for you (a permission prompt, a question, a finished turn).
  Choose **Allow notifications** to get browser notifications.
- **Rename worktree** and **End session** are in the top bar's ⋮ menu.
- **Show changes** on a worktree row shows its diff. You can comment on lines and send the comments to the
  session.
- A red line under a daemon name means its memory is nearly full: stop sessions or builds you do not need.

## The coordinator desk

The app opens on the coordinator desk. See [coordinators](coordinators.md). **All sessions**, at the foot of
the coordinator list, opens the overview of every project, worktree and session.

## Settings

**Settings** (top bar) has tabs for your account, appearance and language (English or Polish), projects,
coordinators, integrations and tokens. **Tokens** holds named GitHub tokens: paste a fine-grained token with
contents read and write on your repositories, so the daemon can clone and push. **Projects** sets each
project's git author for the commits made in sessions.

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

## Bigger or smaller agent pods

The `default` daemon template sets the CPU and memory of coordinator and worker pods and how many may run:

```sh
kubectl --context kind-micold-local -n micold edit daemontemplate default
```

A pod that goes over its memory limit is restarted, and its sessions are lost. Raise the limit for large
builds.

## Problems

- **Not online:** run `mise run doctor`.
- **`Not logged in`:** sign Claude Code in (above).
- **A port is in use:** the command names it. Stop that program or set other ports.
