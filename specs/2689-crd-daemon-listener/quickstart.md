# Quickstart: validate #2689

Prerequisites: kind, kubectl, helm, websocat, jq (`scripts/install-kube-tools.sh kind kubectl helm websocat`), the daemon image built (`mise run image`).

## A. No cluster (unit and contract)

```
mise run test-core                                   # reconcile plan, CRD manifests, schema fixtures, retry, names
scripts/build-lock.sh cargo test -p micold-daemon --test listener_reconcile
scripts/build-lock.sh cargo test -p micold-daemon --test crd_provisioner
scripts/build-lock.sh cargo test -p micold-daemon --test listener_enrollment
scripts/chart-check.sh                               # provisioner.enabled=false renders nothing new, default install renders crd objects, backend pod opt-in, Roles, no ClusterRole
```
Expected: all green; `daemoninstances.yaml` not stale.

## B. kind end to end (FR-018): the `listener` shard

```
MICOLD_E2E_LISTENER=1 MICOLD_E2E_SUITES=ops scripts/e2e-kind.sh
```
The steps and assertions are in [plan.md](./plan.md), *kind e2e plan*. Expected output: `listener: ... ok` lines for A1..A10 and A8b, exit 0, the kind cluster deleted at exit (`MICOLD_E2E_KEEP=1` keeps it).

The `provisioner` shard (`MICOLD_E2E_PROVISIONER=1`) now pins `provisioner.backend: pod` and still passes; the `listener` shard uses the defaults (`provisioner.enabled` true, backend `crd`). Every other kind shard sets `provisioner.enabled=false` (T035) and still passes.

## C. By hand on a kept cluster

```
kubectl -n sessions get daemontemplates,daemoninstances
kubectl -n sessions get pods,pvc,secrets -l micold.dev/instance
kubectl -n sessions auth can-i create pods --as=system:serviceaccount:<ns>:<release>-provisioner   # no
```
Delete the instance and the same `get` shows nothing within 60 s.
