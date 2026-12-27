# Contract: the local stack

**On from the start**: `deploy/environments/local/micold.yaml` sets `networkPolicy.daemons.enabled: true`.

**The owner's choice**: `<data directory>/network-policy.yaml`, optional, never written by the scripts, allowed before the first start.
The keys are those of `networkPolicy.daemons`; what it does not name stays as above.

```yaml
enabled: true          # false turns the policy off
exceptions:
  - cidr: 192.168.1.20/32
    ports: [443]
```

`local-stack-kind.sh` passes its path as the state value `networkPolicyFile`; `deploy/helmfile.yaml.gotmpl` reads it. A file that is not
valid stops the start with the chart's message and leaves a running stack as it is. `local-stack-reset` removes it with the data.

**The fake GitHub** (`fakes`, or the environment `e2e-workers`): the helmfile adds `{podLabels: {app.kubernetes.io/name: fake-github},
namespace: <release namespace>, ports: [8080]}` to the list, after the owner's entries.

**The check**: `scripts/local-stack/local-stack-policy.sh`, `mise run local-stack-policy`. The start runs it after the listener is ready,
ignores its status, and prints its line after the addresses.

| Case | Line | Exit |
|---|---|---|
| on, restricted | `network       daemon pods are restricted (checked)` | 0 |
| on, `NOT RESTRICTED: a daemon pod` in the check's output (the whole string: the printed notes hold the command) | `WARNING: daemon pods are not restricted: …` | 1 |
| on, any other failure | `WARNING: the network check did not work, so it is not known whether daemon pods are restricted: …` | 1 |
| off | `network       daemon pods are not restricted: turned off in <file>`; the check does not run | 0 |
