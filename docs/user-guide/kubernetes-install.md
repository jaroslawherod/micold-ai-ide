# Installing the orchestrator in a Kubernetes cluster

The Helm chart `deploy/helm/micold` runs the orchestrator in a cluster. This page covers the
parts that handle secrets and daemon links; the chart's `README.md` lists every value.

## Keep secrets in Secrets, as files

No secret value goes into `values.yaml`, an environment variable or a log. Create each Secret
yourself and name it in the values; the chart mounts it read-only as files.

| Value | Secret keys | Mounted at |
|---|---|---|
| `orchestrator.auth.secret` | the OAuth client secret files, optionally `bootstrap-code` | `/etc/micold/auth` |
| `orchestrator.signingKey.secret` | `signing-key.pem` | `/etc/micold/signing` |
| `link.tls.secret` | `tls.crt`, `tls.key` | `/etc/micold/link-tls` |
| `orchestrator.ca.secret` | `ca.key`, `ca.crt` | `/etc/micold/ca-seed` (init container only) |

The `[auth]` configuration in `orchestrator.auth.config` points at the files
(`client_secret_file = "/etc/micold/auth/github-secret"`); the chart refuses a `client_secret`
value there. Without `orchestrator.signingKey.secret` the orchestrator generates a signing key in
its data directory. Without a bootstrap Secret it generates the bootstrap code and prints it once
in its log; with one, set `orchestrator.auth.bootstrapCodeFile` to the file in `auth.secret`.

After you change a Secret, run `kubectl rollout restart deployment/<release>-orchestrator`. A
change to the chart's ConfigMap restarts the pod by itself.

## The CA seed

The orchestrator rewrites files beside its CA key, so the CA directory must be writable, and a
Secret mount is not. With `orchestrator.ca.secret` an init container copies `ca.key` and `ca.crt`
into `/var/lib/micold/ca` on the data volume (directory 0700, key 0600) on every start and deletes
the old `server.crt` and `server.key`. The Secret is the source of truth: rotating it and rolling
out replaces the CA, with the consequences in
[the orchestrator's certificate authority](orchestrator-ca.md). The key therefore also lives on the
data volume, so protect and back up that volume like the Secret.

## The link listener

Set `link.enabled=true` to accept daemon links over mutual TLS on port 8443, terminated by the
orchestrator itself (a gateway that terminated TLS would drop the daemon's client certificate). It
needs `orchestrator.ca.secret` and `link.tls.secret`, a certificate signed by that CA that names
the address daemons dial. The chart renders a `Service` of type `LoadBalancer` (change
`link.service.type`, annotations, `loadBalancerClass`, `externalTrafficPolicy`) and nothing at all
while `link.enabled` is false.

The enrollment listener (`orchestrator.enroll.enabled`) listens on 8444 behind a ClusterIP
`Service`; its certificate names `orchestrator.enroll.publicUrl`, by default the in-cluster Service
name. A daemon pod runs `micold-daemon enroll` against that URL and sets its own `[orchestrator]
url` to the link Service, `https://<release>-orchestrator-link.<namespace>.svc:8443`: the
enrollment reply carries no link address.

### Link certificate renewal restarts the pod

The link listener reads its certificate and key once when it starts. A renewed certificate reaches
the pod only after a restart: run `kubectl rollout restart deployment/<release>-orchestrator`
before the certificate's renewal window, or add a reloader annotation in
`orchestrator.podAnnotations` so a tool such as Stakater Reloader does it.

## The client API

The API Service (`<release>-orchestrator-api`, port 8080) exists only with
`orchestrator.api.enabled`, `orchestrator.api.bindAll` and a sign-in provider in
`orchestrator.auth.config` all set. The chart refuses `gateway.enabled` or `ingress.enabled`
otherwise, naming the missing value.
