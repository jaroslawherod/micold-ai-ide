# Contributor guide

Bug reports, ideas and pull requests are welcome. Open an issue first for anything larger than a small fix.

## Set up

```sh
mise trust          # once per clone
mise install        # Rust, node and the other tools
mise tasks          # every task, with a description
```

The kind tasks also need `docker` or `podman`. In a container daemon, use `mise trust && mise install` as the
project's setup command ([daemon images](docs/admin-guide/kubernetes-daemons.md#building-your-own-daemon-image)).

## Build and test

```sh
mise run check         # fast compile check while editing
mise run test-core     # the render-free core only
mise run local-stack   # the whole application in a local cluster
mise run web           # the web client against a mock API
mise run client-test   # web client tests
mise run gate          # CI's merge gate locally (optional; CI is the gate)
```

Builds share one target directory, one build at a time ([shared build](docs/development/shared-build.md)).

## Pull requests

- One change per PR, with tests. A fix ships with an end-to-end test
  ([which test a fix needs](docs/development/kube-e2e.md#which-test-a-fix-needs)).
- Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:` ...); the
  changelog is generated from them.
- A user-facing feature updates the [user guide](docs/user-guide/coordinators.md) or the
  [admin guide](docs/install.md) in the same PR.
- Search for an existing helper before writing a new one; duplication is budgeted
  (`mise run duplication`).
- What CI runs and skips: [CI pipeline](docs/development/ci-pipeline.md).

## Where things live

| Path | What |
|---|---|
| `crates/micold-core` | Render-free logic and the wire protocol |
| `crates/micold-daemon` | Session service (daemon) |
| `crates/micold-orchestrator` | Orchestrator, listener and the `micold-daemon` binary |
| `crates/micold-e2e` | End-to-end tests |
| `apps/client`, `packages/` | Web client and its shared packages |
| `deploy/` | Helm charts and examples |
| `flow/` | The flow framework of projects |
| `scripts/` | Build, CI and autopilot scripts and their tests |
| `specs/` | Feature specs |
| `docs/`, `site/` | Documentation and the site built from it |

## More

- [Web client](docs/development/client.md) and [UI design rules](docs/development/ui-design-rules.md)
- [Use cases](docs/development/session-operations.md), [daemon locks](docs/development/daemon-state-locks.md)
- [Diff guardrails](docs/development/diff-guardrails.md)
- The documentation site: `mise run site-build`, `mise run site-check`
  ([`site/README.md`](site/README.md)); published from release tags.
