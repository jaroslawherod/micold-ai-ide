# Contract: Helm chart changes (`deploy/helm/micold`)

## Values (default: off)

```yaml
provisioner:
  # true: the orchestrator may create pod daemons in `namespace`. Off by default (FR-017).
  enabled: false
  # The one sessions namespace. Empty uses the release namespace.
  namespace: ""
  # The in-cluster URL daemons dial; empty derives <release>.<ns>.svc:<link port>.
  advertiseUrl: ""
```

`values.schema.json` gains the three keys; `provisioner.enabled` with `state.mode=file` and no SQL store fails
to render with a message (D3 Verify). #2492 removes `daemons.mode: sidecar`; this contract assumes pod mode only.

## Rendered objects, only when `provisioner.enabled`

`templates/provisioner-rbac.yaml`:

- `ServiceAccount` `<release>-provisioner`, used by the orchestrator pod (`serviceAccountName`, token
  mounted); when off the pod keeps its default and `automountServiceAccountToken: false` as today.
- `Role` `<release>-provisioner` in `provisioner.namespace` only: `apiGroups: [""]`, `resources: [pods,
  persistentvolumeclaims, secrets]`, `verbs: [create, get, list, delete]`, plus `update` on `secrets` only (credential drift, research D6). No `watch`, `patch`, no `update` on pods or PVCs, no
  `pods/exec`, `pods/portforward`, `events`, `configmaps`, `namespaces`. 
- `RoleBinding` binding the Role to the ServiceAccount, same namespace.
- No `ClusterRole`, no `ClusterRoleBinding` (FR-018, SC-004; `scripts/tests/chart-conformance.test.sh` asserts it).

The orchestrator container gets `MICOLD_PROVISION_POD_NAMESPACE` and `MICOLD_PROVISION_ADVERTISE_URL`; when the
value is empty neither is set and the pod kind is not offered. The example StatefulSet of standing daemons
gets no ServiceAccount change (FR-019).

## Checks

`scripts/chart-check.sh` renders `ci/default.yaml` (asserts zero Role, RoleBinding, provisioner
ServiceAccount) and new `ci/provisioner.yaml` (asserts one namespaced Role listing exactly the resources
above, and kubeconform validity). The kind run (`e2e-kind`) adds the SC-004 negative probe: with the
provisioner token, `get pods` in `kube-system` is refused.
