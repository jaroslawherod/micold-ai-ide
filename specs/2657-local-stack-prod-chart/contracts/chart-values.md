# Contract: chart values, the overlay and the allowed differences

## The two sources (FR-001)

```text
helm upgrade --install micold deploy/helm/micold --namespace micold --create-namespace --kube-context kind-micold-local \
  -f deploy/helm/micold/ci/prod.yaml \
  -f deploy/helm/micold/ci/overlays/local.yaml \
  [-f deploy/helm/micold/ci/local-fakes.yaml]            # MICOLD_LOCAL_FAKES=1 (group b)
  --set daemons.count=<N> --set daemons.enroll.caSha256=<sha256 of ca.crt> [--set daemons.demo=true]   # group e, public fingerprint, group b
  --set capabilityChecks=true --wait --timeout 10m
```

No other `-f`, `--set` or `--set-file`. In particular no secret value is passed (the database password and tokens live in Secrets).

## `ci/prod.yaml` changes (the production render stays byte-identical except what this list says)

| Change | Render effect |
|---|---|
| `+ daemons.enroll.tokenSecret: micold-daemon-tokens` | none at `daemons.count=0` (used only by the daemon StatefulSet); the Secret already exists in `e2e-kind-prod.sh` |

A chart test renders `prod.yaml` before and after on a committed golden file (`scripts/tests/golden/prod-render.sha256`) and fails on any difference.

## New chart keys (default off, see [data-model.md](../data-model.md))

`hostData.bindClaims` (bool), `hostData.dump.enabled` (bool). `values.schema.json` gains both. With the defaults every
existing `ci/*.yaml` renders as before.

Template `templates/hostdata-volumes.yaml`, rendered only when `hostData.path` and `hostData.bindClaims`:

- `PersistentVolume` `<fullname>-data`: `hostPath.path = <hostData.path>/orchestrator-pvc`, capacity `state.persistence.size`, `claimRef` `<ns>/<fullname>-data`.
- for each `i` below `daemons.count` (pod mode): `<fullname>-daemon-<i>`: `<hostData.path>/daemon-pvc-<i>`, capacity `daemons.storage.size`, `claimRef` `<ns>/daemon-<fullname>-daemon-<i>`.
- No database volume (plan D7): the CloudNativePG claim stays on the cluster's default class.
- `hostData.dump.enabled` (default off) adds `templates/hostdata-dump-cronjob.yaml`: a CronJob `<fullname>-db-dump` every 10 minutes (`pg_dump -Fc` as `app` from `<cnpg>-rw`, password from Secret `<cnpg>-app` by `secretKeyRef`) into `<hostData.path>/dumps/app-<UTC time>.dump`, temp name then rename, newest 6 kept.
- all: `storageClassName: micold-hostdata`, `accessModes: [ReadWriteOnce]`, `persistentVolumeReclaimPolicy: Retain`, `hostPath.type: Directory`.

The proof failed, so no database claim is bound or annotated (plan D7).

## The overlay `ci/overlays/local.yaml` (the five groups, FR-002)

| Group | Value keys the overlay (or the script's `--set`) may set; the test lists exactly these |
|---|---|
| (a) images and pull policy | `image.repository`, `image.tag`, `image.pullPolicy`, `daemons.image`, `web.image.repository`, `web.image.tag`, `web.image.pullPolicy`; the fake GitHub image is applied from `deploy/e2e/fake-github.yaml`, not the chart |
| (b) test fakes | `-f ci/local-fakes.yaml` keys (`orchestrator.env`, `daemons.env`), `daemons.demo` |
| (c) access | `orchestrator.auth.secret`, `orchestrator.auth.config`, `orchestrator.api.bindAll` (false), `orchestrator.allowOrigins`, `gateway.enabled`, `gateway.backendTrafficPolicy.enabled`, `web.enabled`, `web.containerPort`, `web.service.port`, and (BUG-2925) `web.service.nodePort`, `orchestrator.api.nodePort`, `orchestrator.api.relayPort` (the `api-relay` container and the `<fullname>-orchestrator-relay` NodePort Service), and (#3267) `link.service.type` (`ClusterIP`: no node port that Kubernetes picks) |
| (d) data binding | `hostData.path`, `hostData.bindClaims`, `state.persistence.storageClass`, `daemons.storage.storageClass`, `hostData.dump.enabled`, and the sizes that go with them (`state.persistence.size`, `daemons.storage.size`) |
| (e) daemon count | `daemons.count` |
| install-time, not a difference | `daemons.enroll.caSha256` (set in both renders of the test), `capabilityChecks` |

Everything else comes from `prod.yaml` and the chart defaults, and is identical: `daemons.mode` (pod), `state.mode` (postgres), `cloudnativepg.enabled`, `resources`,
`daemons.resources` (4 CPU and 8Gi limits, 500m and 512Mi requests: FR-012), probes, `ops`, security contexts, NetworkPolicy, Service types (but the link's, group (c)) and names, the rest of `link.*`, `orchestrator.ca.*`, `orchestrator.enroll.*`.

## The chart test (S1, `scripts/tests/chart-local.test.sh`)

1. Render A = `prod.yaml + --set daemons.count=2 --set daemons.enroll.caSha256=<fixed digest>`; B = A plus the overlay (and B' = B plus `local-fakes.yaml` and `daemons.demo=true`).
2. `diff` the rendered documents (sorted by kind and name). Each differing document or line must match the allow-list of the table above, kept in the test file as `allowed <group> <document or path pattern>`:
   e.g. group (c): the `HTTPRoute` and `BackendTrafficPolicy` absent in B; the `web` Deployment and Service present in B; the `--api-addr` and `--allow-origin` arguments and the `auth-secrets` volume of the orchestrator Deployment;
   group (d): `volumes` / `volumeClaimTemplates` storage class and size lines, the PersistentVolume documents, the orchestrator data volume; group (a): image lines; (e): `replicas`.
   A line matching no pattern fails with the line and "not in an allowed group".
3. Negative controls, each must make the check fail: B plus `--set daemons.mode=sidecar`; `--set state.mode=file`; `--set daemons.resources.limits.cpu=1`; `--set ops.enabled=false`; a changed `orchestrator.enroll.service.type`.
4. Assertions carried from the old test in meaning (FR-017): `daemons.resources` on every daemon container and on no other; `SEED_DEMO` on `micold-daemon-0` only and only with `daemons.demo`;
   the web image on 8731; both origins allowed; the exact `state.mode` refusal; the daemon pod names `micold-daemon-<i>` with ordinals 0 and 1 and `local-<i>` names; each daemon's claim
   bound by a PersistentVolume on its own directory; sidecar-only assertions (daemon containers in the orchestrator pod, hostPath volumes of the orchestrator pod for daemons) move to a test of
   `ci/local-sidecar.yaml`, which keeps rendering until #2492 M5b (the previous release's values).
5. `scripts/chart-check.sh` adds `ci/overlays/*.yaml`: lint and kubeconform with `-f ci/prod.yaml -f <overlay> --set daemons.count=2 --set daemons.enroll.caSha256=<digest>`; the top-level `ci/*.yaml` loop is unchanged.
