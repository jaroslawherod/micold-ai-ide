# Contract: chart values and rendering

```yaml
provisioner:
  enabled: false          # unchanged (#1957)
  backend: pod            # new: pod | crd (FR-015)
  crd:
    template: default     # the DaemonTemplate the orchestrator's daemons use (D10)
listener:
  enabled: false          # FR-013; needs provisioner.enabled and backend: crd, else `fail`
  image: ""               # empty: the release's daemon image
  replicas: 2             # lease picks one reconciler (FR-016)
  resources: {}
  credential:
    existingSecret: ""
daemonTemplates:          # rendered as DaemonTemplate objects; default one from these values
  default:
    image: ""             # empty: the release's daemon image
    roles: {coordinator: {cpuMilli: 1000, memoryBytes: 2147483648}, worker: {cpuMilli: 4000, memoryBytes: 6442450944}}
    storage: {size: 5Gi, className: "", retention: delete}
    allowedSecrets: []
    maxInstances: 4       # per template: each DaemonTemplate counts only its own instances
```

## What renders

| Condition | Objects |
|---|---|
| `listener.enabled=false` (default) | none new (SC-004); `provisioner.backend: crd` without it fails the render |
| `backend: pod` + `provisioner.enabled` | exactly today's `provisioner-rbac.yaml` |
| `backend: crd` | **no** pod Role; ServiceAccount `-listener`, Role `-listener`, RoleBinding, Deployment `-listener`, credential Secret, NetworkPolicy egress (API server, orchestrator enroll Service), `DaemonTemplate` per `daemonTemplates` entry, Role `-orchestrator-instances` + RoleBinding on the existing provisioner ServiceAccount |

## Roles (sessions namespace only, no ClusterRole; FR-011, SC-003)

- Listener: `pods, persistentvolumeclaims`: get list watch create delete; `secrets`: get list create update delete; `micold.dev` `daemoninstances, daemontemplates`: get list watch; `daemoninstances` `update, patch` (finalizer); `daemoninstances/status`: get patch update; `daemontemplates/status`: get patch update; `events`: create patch; `coordination.k8s.io` `leases`: get list watch create update.
- Orchestrator (backend crd): `daemoninstances`: create get list watch delete patch (patch only for `suspended`); `daemontemplates`: get list; `leases`: get. **No** `pods`, `persistentvolumeclaims`, `secrets`.
- Install note: CRDs are applied with `kubectl apply -f deploy/helm/micold/crds/` on upgrade.

`scripts/chart-check.sh` cases: default renders nothing new; `backend: crd` without `listener.enabled` fails; with it the rendered Roles match the lists above byte-for-byte in verbs and contain no `ClusterRole`, no `pods`/`secrets` rule for the orchestrator ServiceAccount; credential Secret mounted in both Deployments only.

## Listener configuration

The listener Deployment gets, from the chart: the sessions namespace, the orchestrator enrollment URL for `/listener/v1`, `provisioner.advertiseUrl` (what `pod::config_toml` writes as the daemon's `[orchestrator] url`, so changing it restarts the listener and applies to the next pod), the helper image, and the credential Secret.
