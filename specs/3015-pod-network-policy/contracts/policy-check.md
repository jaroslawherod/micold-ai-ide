# Contract: the check

The one documented command. Here and in the install guide and the chart's README it is written for the release `micold` in the namespace
`micold`; the notes print it with the installation's own names, `{{ .Release.Name }}` and `{{ .Release.Namespace }}`. Apart from those two
names the text is the same in all three. No placeholder in angle brackets: a shell reads `<release>` as a redirection.

```sh
out=$(helm test micold -n micold --timeout 1m 2>&1); rc=$?; printf '%s\n' "$out"; [ $rc = 0 ] || case $out in *"NOT RESTRICTED"": a daemon pod"*) ;; *) echo "THE TEST DID NOT WORK";; esac; (exit $rc)
```

It prints what Helm prints and keeps Helm's status. When it fails and no line says `NOT RESTRICTED: a daemon pod`, it says `THE TEST DID NOT WORK`
itself, so a pod that did not start or finish, which prints no line, still gives a verdict (FR-011). Exit 0 only when a pod with the daemon label cannot open a connection that an ordinary
pod can open before and after it.

| Order | Object | Passes when | Its line |
|---|---|---|---|
| 0, 1 | Service and Deployment `<release>-policy-target` | created | |
| 2 | Pod `<release>-policy-check-before` | it reaches the target within 30 s | `ok: an ordinary pod reaches …` or `THE TEST DID NOT WORK: …` |
| 3 | Pod `<release>-policy-check-daemon` (label `micold.dev/daemon: policy-check`) | three tries in a row fail within 30 s | `ok: a daemon pod cannot reach …` or `NOT RESTRICTED: a daemon pod reached …` |
| 4 | Pod `<release>-policy-check-after` | as 2 | as 2 |

How to read a failure: **only** a line `NOT RESTRICTED` says that daemon pods are not restricted. Every other failure, a pod that could not
start included, means that the test did not work.

The check needs Helm 3.18 or newer (R5): an older one prints no pod line, so every failure reads `THE TEST DID NOT WORK`. The guide names that
version.

- The hooks render in every installation, with the policy off and without the provisioner too: `helm test` then fails with
  `NOT RESTRICTED` and never passes for want of a test.
- All objects: `helm.sh/hook: test`; deleted before a run, on success and on failure, so an interrupted run blocks nothing (FR-012).
- Pods: the chart's pinned busybox and shared security contexts, small requests equal to limits, `restartPolicy: Never`,
  `activeDeadlineSeconds: 50`, no service account token. The loops end by the clock within 30 s, so a pod that starts in time prints its
  line. The deadline also counts the image pull: a pod that does not start, or is stopped at the deadline, prints none, and the command
  above gives the verdict.
- The target listens on 8080, which no rule opens. So the check shows that a daemon pod cannot connect to another pod on a port
  the policy does not allow; it does not try the blocked ranges on 443. An exception that covers the target (a range with the pods'
  addresses on 8080) makes it say `NOT RESTRICTED`, which is meant: such a daemon pod does reach other pods.
- Helm 3.18 or newer prints the notes after `helm test`, and the notes hold the command itself. So the command looks for the whole
  verdict `NOT RESTRICTED: a daemon pod`, written as two quoted parts that its own text never joins. Nothing else in the notes may hold
  that string. `helm test --hide-notes` is not used: Helm 4.3.2 has no such flag.
- The target's address comes from the Service variable of the container; without it the pod says `THE TEST DID NOT WORK`.
- The daemon pod has the label alone, not the `managed-by: micold` that would make it Micold's (R2).
- At most 3 minutes: each pod at most 50 s, and a failure ends the run.
