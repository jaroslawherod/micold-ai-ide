#!/usr/bin/env bash
# Proof: CloudNativePG on a kept host data directory (#2657 M1 T001, plan.md "First proof"). The
# `proof` shard of CI's `kube-prod-e2e` runs this; it is temporary and goes when the `local` shard's
# L10 carries the same assertion. No chart and no image: a kind cluster with the host directory
# mounted as deploy/kind/local.yaml does, the pinned operator, and the objects the chart will render
# (StorageClass micold-hostdata, a PersistentVolume with a claimRef on /var/micold-local/cnpg, a Cluster).
# Each rung prints `proof: <rung> ok|FAILED <why>`; the script stops at the rung that answers the
# question and prints what it observed (initdb Job log, operator log, the directory).
#
#   P-write     a cluster starts on the empty directory: pgdata/PG_VERSION, a marker row as `app`
#   P-recreate  delete Cluster, claim, PV and the kind cluster, keep the directory; a new cluster on it:
#               (a) starts on the kept pgdata (marker present), (b) initdb fails, data untouched, (c) empties it
#   P-adopt     after (b) or (c): the directory restored from the copy, the claim pre-created owned by the Cluster
#   P-password  `app` connects with the password of the bootstrap Secret kept across the recreation
#   P-uri       the `<cluster>-app` Secret's `uri` names the same password and connects
#
#   MICOLD_E2E_CLUSTER kind cluster name (micold-proof)   MICOLD_E2E_KEEP=1 keep the cluster afterwards
# Needs docker or podman, kind, kubectl, openssl; Linux amd64 only. Uses sudo for the postgres-owned directory.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT_NAME=e2e-kind-cnpg-persist
CLUSTER="${MICOLD_E2E_CLUSTER:-micold-proof}"
NS=micold
LOG_DIR="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$CLUSTER}"
DB=micold-db
SC=micold-hostdata
PV=micold-hostdata-cnpg
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"
require_environment openssl

root() { if [ "$(id -u)" -eq 0 ]; then "$@"; else sudo -n "$@"; fi; }

work="$(mktemp -d "${TMPDIR:-/tmp}/micold-proof-XXXXXX")"
data="$work/data"
mkdir -p "$data"
chmod 0777 "$data"
# The kubelet would create the hostPath as root:root 0755, which the non-root CNPG instance (UID 26)
# cannot write (proof run ec4fb54bf: Init:Error). Pre-create it owned by 26:26, as the local stack must (T005/T011).
mkdir -p "$data/cnpg"
root chown 26:26 "$data/cnpg" 2>/dev/null || true
root chmod 0777 "$data/cnpg"
kind delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
cleanup() {
  local rc=$?
  finish_run "$rc"
  root rm -rf "$work" >/dev/null 2>&1 || true
  exit "$rc"
}
trap cleanup EXIT

PASSWORD="$(openssl rand -hex 16)"
proof() { say "proof: $1 $2${3:+ $3}"; }

# ensure_cluster: a kind cluster whose node mounts $data at /var/micold-local (the local.yaml shape).
ensure_cluster() {
  sed "s|__MICOLD_LOCAL_DATA_DIR__|$data|" "$ROOT/deploy/kind/local.yaml" >"$work/kind.yaml"
  say "creating kind cluster $CLUSTER with $data mounted at /var/micold-local"
  kind create cluster --name "$CLUSTER" --config "$work/kind.yaml" --wait 300s
  apply_server_side "$(manifest cloudnative-pg)"
  wait_deployment cnpg-system cnpg-controller-manager 300s
}

# apply_storage: the StorageClass, the PV (claimRef to the operator's claim) and the bootstrap Secret
# with the kept password. apply_claim <cluster-uid>: the claim pre-created as the operator would make it
# (operator v1.31.0 lists a cluster's claims by their controller ownerReference, reads the instance serial
# from the nodeSerial annotation, and re-attaches a Pod to a ready claim that has none: "dangling").
apply_storage() {
  k create namespace "$NS" >/dev/null 2>&1 || true
  k apply -f - >/dev/null <<EOF
apiVersion: storage.k8s.io/v1
kind: StorageClass
metadata: {name: $SC}
provisioner: kubernetes.io/no-provisioner
volumeBindingMode: Immediate
reclaimPolicy: Retain
---
apiVersion: v1
kind: PersistentVolume
metadata: {name: $PV}
spec:
  capacity: {storage: 1Gi}
  accessModes: [ReadWriteOnce]
  persistentVolumeReclaimPolicy: Retain
  storageClassName: $SC
  claimRef: {namespace: $NS, name: $DB-1}
  hostPath: {path: /var/micold-local/cnpg, type: DirectoryOrCreate}
---
apiVersion: v1
kind: Secret
metadata: {name: $DB-bootstrap, namespace: $NS}
type: kubernetes.io/basic-auth
stringData: {username: app, password: "$PASSWORD"}
EOF
}

apply_claim() {
  k apply -f - >/dev/null <<EOF
apiVersion: v1
kind: PersistentVolumeClaim
metadata:
  name: $DB-1
  namespace: $NS
  labels: {cnpg.io/cluster: $DB, cnpg.io/instanceName: $DB-1, cnpg.io/pvcRole: PG_DATA, cnpg.io/instanceRole: primary, role: primary}
  annotations: {cnpg.io/nodeSerial: "1", cnpg.io/pvcStatus: ready}
  ownerReferences:
    - {apiVersion: postgresql.cnpg.io/v1, kind: Cluster, name: $DB, uid: "$1", controller: true, blockOwnerDeletion: true}
spec:
  accessModes: [ReadWriteOnce]
  storageClassName: $SC
  volumeName: $PV
  resources: {requests: {storage: 1Gi}}
EOF
}

# apply_db [paused]: `paused` sets cnpg.io/reconciliationLoop=disabled so the claim can be created first.
apply_db() {
  local ann=""
  [ "${1:-}" = paused ] && ann=', annotations: {cnpg.io/reconciliationLoop: disabled}'
  k apply -f - >/dev/null <<EOF
apiVersion: postgresql.cnpg.io/v1
kind: Cluster
metadata: {name: $DB, namespace: $NS$ann}
spec:
  instances: 1
  storage: {size: 1Gi, storageClass: $SC}
  bootstrap:
    initdb: {database: app, owner: app, secret: {name: $DB-bootstrap}}
EOF
}

# wait_db <seconds>: 0 when the Cluster is Ready, 1 when the initdb Job failed or the time ran out.
wait_db() {
  local i
  for ((i = 0; i < $1; i += 5)); do
    k -n "$NS" wait "cluster/$DB" --for=condition=Ready --timeout=1s >/dev/null 2>&1 && return 0
    [ "$(k -n "$NS" get jobs -o jsonpath='{.items[*].status.failed}' 2>/dev/null | tr -d ' ')" = "" ] || return 1
    sleep 4
  done
  return 1
}

# observe <label>: what the operator did, always printed.
observe() {
  say "---- observed ($1) ----"
  k -n "$NS" get cluster,pods,jobs,pvc -o wide 2>&1 | head -40 || true
  k get pv "$PV" -o wide 2>&1 || true
  k -n "$NS" describe cluster "$DB" 2>&1 | grep -E 'Phase|Message|Reason|Status:|Current Primary' | head -10 || true
  for job in $(k -n "$NS" get jobs -o name 2>/dev/null); do
    say "log of $job:"
    k -n "$NS" logs "$job" --all-containers --tail=60 2>&1 || true
  done
  for pod in $(k -n "$NS" get pods -o name 2>/dev/null); do
    say "log of $pod (all containers, previous):"
    k -n "$NS" logs "$pod" --all-containers --previous --tail=60 2>&1 || true
    say "log of $pod (all containers):"
    k -n "$NS" logs "$pod" --all-containers --tail=60 2>&1 || true
  done
  say "operator log (tail):"
  k -n cnpg-system logs deploy/cnpg-controller-manager --tail=60 2>&1 || true
  say "host directory:"
  root ls -la "$data" "$data/cnpg" "$data/cnpg/pgdata" 2>&1 | head -40 || true
  say "---- end observed ----"
}

# sql <user> <password> <sql>: psql in the instance pod over TCP.
sql() { k -n "$NS" exec "$DB-1" -c postgres -- env "PGPASSWORD=$2" psql -h 127.0.0.1 -U "$1" -d app -tAc "$3"; }

fail() { proof "$1" FAILED "$2" >&2; observe "$1" >&2; exit 1; }

# ---- P-write ----
ensure_cluster
apply_storage
apply_db
wait_db 360 || fail P-write "the Cluster did not become Ready on the empty directory"
[ -f "$data/cnpg/pgdata/PG_VERSION" ] || root test -f "$data/cnpg/pgdata/PG_VERSION" || fail P-write "no pgdata/PG_VERSION under the host directory"
sql app "$PASSWORD" "create table proof_marker(v text); insert into proof_marker values ('kept-$PASSWORD');" >/dev/null \
  || fail P-write "could not write the marker row as app"
proof P-write ok "pgdata/PG_VERSION in the host directory, marker row written"

# ---- P-recreate ----
k -n "$NS" exec "$DB-1" -c postgres -- psql -U postgres -tAc checkpoint >/dev/null 2>&1 || true
say "deleting the Cluster, its claim, the PV and the kind cluster; the directory stays"
k -n "$NS" delete cluster "$DB" --wait=true --timeout=180s >/dev/null
# Postgres is stopped now: the copy that tells (b) from (c) after the next start.
root cp -a "$data" "$work/data.before"
k -n "$NS" delete pvc --all --wait=true --timeout=60s >/dev/null 2>&1 || true
k delete pv "$PV" --wait=true --timeout=60s >/dev/null 2>&1 || true
kind delete cluster --name "$CLUSTER" >/dev/null 2>&1
root test -f "$data/cnpg/pgdata/PG_VERSION" || fail P-recreate "the directory lost pgdata/PG_VERSION by deleting the cluster alone"

ensure_cluster
apply_storage
apply_db
state=""
if wait_db 240; then
  if sql app "$PASSWORD" "select v from proof_marker" 2>/dev/null | grep -q "kept-$PASSWORD"; then
    state=a
  else
    state=c
  fi
else
  if root test -f "$data/cnpg/pgdata/PG_VERSION" && root diff -rq "$work/data.before/cnpg/pgdata" "$data/cnpg/pgdata" >/dev/null 2>&1; then
    state=b
  elif root test -f "$data/cnpg/pgdata/PG_VERSION"; then
    state=b-changed
  else
    state=c
  fi
fi
observe "P-recreate state=$state"
case "$state" in
  a) proof P-recreate ok "(a) the operator started Postgres on the kept pgdata, marker present" ;;
  b) proof P-recreate FAILED "(b) the operator did not start on the non-empty directory; data untouched; trying P-adopt" >&2 ;;
  b-changed) fail P-recreate "(b') the operator did not start and the directory differs from the copy; see the diff" ;;
  *) proof P-recreate FAILED "(c) the operator re-ran initdb (it renames a kept pgdata to pgdata_<time> and creates a new one); restoring the copy and trying P-adopt" >&2 ;;
esac

# ---- P-adopt (after (b) or (c)) ----
if [ "$state" != a ]; then
  say "deleting the new Cluster, claim, jobs and PV"
  k -n "$NS" delete cluster "$DB" --wait=true --timeout=180s >/dev/null 2>&1 || true
  k -n "$NS" delete job --all --wait=true --timeout=60s >/dev/null 2>&1 || true
  k -n "$NS" delete pvc --all --wait=true --timeout=60s >/dev/null 2>&1 || true
  k delete pv "$PV" --wait=true --timeout=60s >/dev/null 2>&1 || true
  if [ "$state" = c ]; then
    say "restoring the directory from the copy taken before the recreation (contents only: the kind node bind-mounts it)"
    root find "$data/cnpg" -mindepth 1 -delete
    root cp -a "$work/data.before/cnpg/." "$data/cnpg/"
    root test -f "$data/cnpg/pgdata/PG_VERSION" || fail P-adopt "restoring the copy failed"
  fi
  say "creating the Cluster paused, then its claim as the operator would, owned by the Cluster"
  apply_storage
  apply_db paused
  uid="$(k -n "$NS" get cluster "$DB" -o jsonpath='{.metadata.uid}')"
  apply_claim "$uid"
  k -n "$NS" annotate cluster "$DB" cnpg.io/reconciliationLoop- >/dev/null
  if wait_db 240 && sql app "$PASSWORD" "select v from proof_marker" 2>/dev/null | grep -q "kept-$PASSWORD"; then
    observe "P-adopt ok"
    proof P-adopt ok "the operator adopted the pre-created claim and started on the kept pgdata, marker present"
  else
    fail P-adopt "the operator did not start on the kept pgdata with the claim pre-created"
  fi
fi

# ---- P-password ----
sql app "$PASSWORD" "select 1" >/dev/null 2>&1 || fail P-password "app does not connect with the password of the kept bootstrap Secret"
proof P-password ok "app connects with the password kept across the recreation"

# ---- P-uri ----
uri="$(k -n "$NS" get secret "$DB-app" -o jsonpath='{.data.uri}' | base64 -d)"
case "$uri" in
  *"$PASSWORD"*) ;;
  *) fail P-uri "the $DB-app Secret's uri does not name the kept password" ;;
esac
k -n "$NS" exec "$DB-1" -c postgres -- psql "$uri" -tAc "select 1" >/dev/null 2>&1 || fail P-uri "the uri of $DB-app does not connect"
proof P-uri ok "the $DB-app Secret's uri names the kept password and connects"
say "proof: all rungs ok"
