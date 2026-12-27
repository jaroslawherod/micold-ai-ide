# Contract: chart values and rendering

```yaml
provisioner:
  enabled: true           # now true by default (jaro 2026-12-18; was false in #1957); `false` renders zero new objects
  backend: crd            # new: crd | pod, default crd (jaro 2026-12-18; FR-015); pod is the opt-in alternative
  crd:
    template: default     # the DaemonTemplate the orchestrator's daemons use (D10)
listener:
  enabled: true           # FR-013: on by default, rendered only with provisioner.enabled and backend: crd; `false` with that combination fails the render
  image: ""               # empty: the release's daemon image
  replicas: 2             # lease picks one reconciler (FR-016)
  resources: {}
  credential:
    existingSecret: ""
daemonTemplates:          # rendered as DaemonTemplate objects; default one from these values
  default:
    image: ""             # empty: the release's daemon image
    roles: {coordinator: {cpu: {requests: "1", limits: "1"}, memory: {requests: 2Gi, limits: 2Gi}}, worker: {cpu: {requests: "4", limits: "4"}, memory: {requests: 6Gi, limits: 6Gi}}}
    storage: {size: 5Gi, className: "", retention: delete}
    allowedSecrets: []
    maxInstances: 4       # per template: each DaemonTemplate counts only its own instances
```

## What renders

| Condition | Objects |
|---|---|
| `provisioner.enabled=false` (opt-out) | none new (SC-004), whatever `backend` and `listener.enabled` say |
| default values (provisioner on, backend `crd`) | same as the last row; prerequisites missing (no postgres state, enroll or link) do not fail the render of a defaulted `enabled`: the provisioner objects are skipped and `NOTES.txt` warns; an explicit `enabled: true` still fails (T035, Q4 decided) |
| `provisioner.enabled` + `listener.enabled=false` + backend `crd` | the render fails |
| `backend: pod` + `provisioner.enabled` (opt-in) | exactly today's `provisioner-rbac.yaml`; no listener, no instance Role, no `DaemonTemplate` |
| `backend: crd` (default) + `provisioner.enabled` | **no** pod Role; ServiceAccount `-listener`, Role `-listener`, RoleBinding, Deployment `-listener`, credential Secret, NetworkPolicy egress (API server, orchestrator enroll Service), `DaemonTemplate` per `daemonTemplates` entry, Role `-orchestrator-instances` + RoleBinding on the existing provisioner ServiceAccount |

## Roles (sessions namespace only, no ClusterRole; FR-011, SC-003)

- Listener: `pods, persistentvolumeclaims`: get list watch create delete; `secrets`: get list create update delete; `micold.dev` `daemoninstances, daemontemplates`: get list watch; `daemoninstances` `update, patch` (finalizer); `daemoninstances/status`: get patch update; `daemontemplates/status`: get patch update; `events`: create patch; `coordination.k8s.io` `leases`: get list watch create update.
- Orchestrator (backend crd): `daemoninstances`: create get list watch delete patch (patch only for `suspended`); `daemontemplates`: get list; `leases`: get. **No** `pods`, `persistentvolumeclaims`, `secrets`.
- Install note: the CRDs ship in `crds/` and are installed on first `helm install`; on upgrade apply them with `kubectl apply -f deploy/helm/micold/crds/` first (helm does not upgrade `crds/`).
- Upgrade path (never used the provisioner): the new default turns it on at `helm upgrade` (listener, instance Role, `DaemonTemplate`; no pod until a daemon is added). Opt out with `provisioner.enabled: false`. Apply `crds/` first.
- Upgrade path: an install already using the pod backend (`provisioner.enabled: true`, no `backend` key) MUST set `provisioner.backend: pod` before upgrading, else the default `crd` renders a listener and drops the pod Role, leaving its pod daemons unowned. No automatic migration; backends are never mixed (FR-015).

`scripts/chart-check.sh` cases: `provisioner.enabled=false` renders nothing new; default values (no `provisioner.*` set) render the `crd` objects and no pod Role; `backend: pod` renders today's pod Role only; a default render with sqlite state or enroll off does not fail; `backend: crd` with `listener.enabled=false` fails; with it the rendered Roles match the lists above byte-for-byte in verbs and contain no `ClusterRole`, no `pods`/`secrets` rule for the orchestrator ServiceAccount; credential Secret mounted in both Deployments only.

## Listener configuration

The listener Deployment gets, from the chart: the sessions namespace, the orchestrator enrollment URL for `/listener/v1`, `provisioner.advertiseUrl` (what `pod::config_toml` writes as the daemon's `[orchestrator] url`, so changing it restarts the listener and applies to the next pod), the helper image, and the credential Secret.
