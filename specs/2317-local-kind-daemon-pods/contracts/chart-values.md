# Contract: chart values and render (#2317)

Chart `deploy/helm/micold`. Only the keys below change; every other value and its render stay as
they are.

## `values.yaml`

```yaml
daemons:
  count: 0            # unchanged chart default
  # new: requests and limits of every daemon sidecar container (#2317)
  resources:
    requests:
      cpu: 500m
      memory: 512Mi
    limits:
      cpu: "4"
      memory: 6Gi
```

## `values.schema.json`

`daemons.properties.resources`:

```json
{
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "requests": { "type": "object", "additionalProperties": { "type": ["string", "number"] } },
    "limits":   { "type": "object", "additionalProperties": { "type": ["string", "number"] } }
  }
}
```

A value outside this shape (`daemons.resources.cpu: 4`, `daemons.resources.limits: 4`) fails
`helm template` with a schema error.

## `ci/local.yaml`

`daemons.count: 1` becomes `daemons.count: 2`.

## Render

For every `i < daemons.count`, container `daemon-<i>` of Deployment `<release>-orchestrator` carries:

```yaml
resources:
  limits: {cpu: "4", memory: 6Gi}
  requests: {cpu: 500m, memory: 512Mi}
```

(the values of `daemons.resources`, whatever they are). The containers `orchestrator`, `test-daemon`,
`seed-<i>`, `corrupt-registry` and the web Deployment's container do not get them: the orchestrator
keeps the top-level `resources` (default `{}`, no `resources:` key).

`seed-<i>` has `SEED_DEMO: "1"` only for `i = 0`, and only with `daemons.demo: true`.

## Chart tests (`scripts/tests/chart-local.test.sh`)

| Render | Assertion |
|---|---|
| `-f ci/local.yaml` | containers `daemon-0` and `daemon-1`, inits `seed-0` and `seed-1`, volumes `daemon-0`/`daemon-1` on `/var/micold-local/daemon-<i>`; each daemon container's own volume only; `HOME` inside its own directory |
| `-f ci/local.yaml` | each `daemon-<i>`: `limits.cpu == "4"`, `limits.memory == "6Gi"`, `requests.cpu == "500m"`, `requests.memory == "512Mi"`; no `resources` on any other container or init container |
| `-f ci/e2e.yaml -f ci/tokens.yaml` | three daemon containers, each with the four default values |
| `-f ci/local.yaml --set-string daemons.resources.limits.cpu=2 --set daemons.resources.requests.memory=1Gi` | every daemon container carries `"2"` and `1Gi` for those keys (quantities compared as strings), and the other two defaults |
| `-f ci/local.yaml --set daemons.count=3` | three daemon containers, all bounded |
| `-f ci/local.yaml --set daemons.demo=true` | `SEED_DEMO` on `seed-0` only |
| `--set daemons.resources.cpu=4` | refused by the schema |
