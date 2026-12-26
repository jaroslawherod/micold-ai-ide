# Data model

No stored data, no CRD and no API type changes. The entities are chart values and the objects they render.

## Policy setting (`networkPolicy.daemons`)

| Field | Type | Default | Rule |
|---|---|---|---|
| `enabled` | boolean | `false` | independent of `networkPolicy.enabled` and of node ports (FR-001) |
| `exceptions` | list of Exception | `[]` | one list for the installation (FR-007) |

A missing `networkPolicy.daemons` counts as off (R6).

## Exception

| Field | Type | Rule |
|---|---|---|
| `cidr` | string | an IPv4 or IPv6 range. Exactly one of `cidr` and `podLabels` |
| `podLabels` | map of strings | at least one label; the pods' own labels |
| `namespace` | string | only with `podLabels`; empty: the sessions namespace |
| `ports` | list | at least one: a number (TCP), or `{port, endPort?, protocol?}` with `TCP` or `UDP`; 1 to 65535, `endPort` not below `port` |

## Rendered objects

| Object | Namespace | When |
|---|---|---|
| NetworkPolicy `<release>-daemons` | sessions | `daemons.enabled` |
| Test hooks: Service and Deployment `<release>-policy-target`, Pods `<release>-policy-check-before`, `-daemon`, `-after` | sessions | always (FR-011: with the policy off the check fails) |
| Warning in the notes | - | the provisioner is on and `daemons.enabled` is not |

The hooks exist in the cluster only while the check runs.

## The policy's states

`off` (no object) and `on`. Setting it changes one NetworkPolicy object; no Deployment, DaemonTemplate or DaemonInstance changes, so no pod
restarts (FR-013). An owner of the local stack changes the same state through the file `network-policy.yaml` (R7).
