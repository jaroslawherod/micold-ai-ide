# Contract: chart values and the policy

```yaml
networkPolicy:
  daemons:
    enabled: true
    exceptions:
      - podLabels: {app.kubernetes.io/name: gitea}   # pods, by their own labels
        namespace: tools                             # empty: the sessions namespace
        ports: [3000]                                # the pods' port, not the Service's; TCP
      - cidr: 192.168.1.20/32                        # an address range
        ports: [443, {port: 53, protocol: UDP}, {port: 8000, endPort: 8010}]
```

## The policy with no exception

NetworkPolicy `<release>-daemons` in the sessions namespace; pods with the label `micold.dev/daemon`; types Ingress and Egress; no ingress rule.

| Egress to | Ports |
|---|---|
| `networkPolicy.dns` | 53 UDP and TCP |
| the orchestrator pods, in the release's namespace | `link.port` when `link.enabled`; 8444 when `orchestrator.enroll.enabled`; no rule when neither is |
| 0.0.0.0/0 except 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 100.64.0.0/10, 169.254.0.0/16 and the IPv4 ranges of `networkPolicy.clusterCIDRs` | 443 TCP |

Then one rule per exception.

## Refused at render

The message is `networkPolicy.daemons.exceptions[<n>]: <fault>`, `<n>` counted from 0.

| Entry | Fault |
|---|---|
| neither `cidr` nor `podLabels` (also `namespace` alone, empty labels) | needs a destination: cidr or podLabels |
| both | cidr and podLabels do not go together |
| `namespace` with `cidr` | namespace goes only with podLabels |
| no or empty `ports` | needs at least one port |
| `cidr` not a range | `<value>` is not an address range such as 192.168.1.20/32 |
| a port out of range, `endPort` below `port`, another protocol | names the port and what is allowed |

The policy with an empty `networkPolicy.dns` is refused too: a rule without a peer would open port 53 to everybody.
An unknown key is refused by the schema. Refused while the policy is off as well, so a bad list does not wait for the day it is turned on.

## Notes after install and upgrade

With the provisioner on and the policy off: `WARNING: nothing limits what coordinator and worker pods can reach on the network. Set
networkPolicy.daemons.enabled=true …`, with the guide's section. With the policy on: no warning, and one line with the check's command.
