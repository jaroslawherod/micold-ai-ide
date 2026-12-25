# Contract: the check

`helm test <release> -n <namespace> --timeout 1m`. Exit 0 only when a pod with the daemon label cannot open a connection that an ordinary
pod can open before and after it.

| Order | Object | Passes when | Its line |
|---|---|---|---|
| 0, 1 | Service and Deployment `<release>-policy-target` | created | |
| 2 | Pod `<release>-policy-check-before` | it reaches the target within 30 s | `ok: an ordinary pod reaches …` or `THE TEST DID NOT WORK: …` |
| 3 | Pod `<release>-policy-check-daemon` (label `micold.dev/daemon: policy-check`) | three tries in a row fail within 30 s | `ok: a daemon pod cannot reach …` or `NOT RESTRICTED: a daemon pod reached …` |
| 4 | Pod `<release>-policy-check-after` | as 2 | as 2 |

How to read a failure: **only** a line `NOT RESTRICTED` says that daemon pods are not restricted. Every other failure, a pod that could not
start included, means that the test did not work.

- All objects: `helm.sh/hook: test`; deleted before a run, on success and on failure, so an interrupted run blocks nothing (FR-012).
- Pods: the chart's pinned busybox and shared security contexts, small requests equal to limits, `restartPolicy: Never`,
  `activeDeadlineSeconds: 50`, no service account token. The loops end by the clock before that deadline, so the line is always printed.
- The target's address comes from the Service variable of the container; without it the pod says `THE TEST DID NOT WORK`.
- The daemon pod has the label alone, not the `managed-by: micold` that would make it Micold's (R2).
- At most 3 minutes: each pod at most 50 s, and a failure ends the run.
