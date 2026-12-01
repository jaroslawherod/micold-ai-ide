# Contract: chart value `hostData.path`

```yaml
hostData:
  # A directory on the (single) node holding all state as hostPath subdirectories: postgres/,
  # orchestrator/, daemon-<i>/. Empty: today's PVC/emptyDir volumes. Local kind stack only.
  path: ""
```

Schema: string; when non-empty must be an absolute path (`^/`).

| `hostData.path` | Postgres `data` | orchestrator `data` | `daemon-<i>` | PVC `<fullname>-data` |
|---|---|---|---|---|
| `""` | volumeClaimTemplate or emptyDir (unchanged) | PVC or emptyDir (unchanged) | emptyDir | as today |
| `/var/micold-local` | `hostPath /var/micold-local/postgres` type Directory | `hostPath .../orchestrator` | `hostPath .../daemon-<i>` | not rendered |

`ci/local.yaml` sets `hostData.path: /var/micold-local` and drops `state.persistence`.
