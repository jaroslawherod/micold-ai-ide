{{/*
The release's base name: the release name, cut to the 63 characters a Kubernetes name allows.
*/}}
{{- define "micold.fullname" -}}
{{- .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{- define "micold.labels" -}}
app.kubernetes.io/name: micold
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" }}
{{- end -}}

{{/* Selector labels of one component (`orchestrator`, `web`); pass (list $ "<component>"). */}}
{{- define "micold.selectorLabels" -}}
{{- $root := index . 0 -}}
app.kubernetes.io/name: micold
app.kubernetes.io/instance: {{ $root.Release.Name }}
app.kubernetes.io/component: {{ index . 1 }}
{{- end -}}

{{/* image.repository:tag, the tag defaulting to the chart's appVersion. Pass (list $ .Values.image). */}}
{{- define "micold.image" -}}
{{- $root := index . 0 -}}
{{- $image := index . 1 -}}
{{- printf "%s:%s" $image.repository (default $root.Chart.AppVersion $image.tag) -}}
{{- end -}}

{{/*
FR-003, FR-020 of #1732: the chart runs `state.mode=file` (a JSON registry on the data volume) and
`state.mode=postgres` (the #1948 store, with exactly one of `postgres.enabled`, `database.existingSecret` and `cloudnativepg.enabled`).
Anything else, `sqlite` included (the store's local-only mode), fails rather than deploying
something that ignores the setting.
*/}}
{{- define "micold.stateMode" -}}
{{- $mode := .Values.state.mode -}}
{{- if not (has $mode (list "file" "postgres")) -}}
{{- fail (printf "state.mode=%s is not supported by this chart: use file or postgres" $mode) -}}
{{- end -}}
{{- if eq $mode "postgres" -}}
{{- $sources := 0 -}}
{{- if .Values.postgres.enabled -}}{{- $sources = add1 $sources -}}{{- end -}}
{{- if .Values.database.existingSecret -}}{{- $sources = add1 $sources -}}{{- end -}}
{{- if .Values.cloudnativepg.enabled -}}{{- $sources = add1 $sources -}}{{- end -}}
{{- if ne (int $sources) 1 -}}
{{- fail "state.mode=postgres needs exactly one of postgres.enabled, database.existingSecret and cloudnativepg.enabled" -}}
{{- end -}}
{{- else if .Values.cloudnativepg.enabled -}}
{{- fail "cloudnativepg.enabled needs state.mode=postgres" -}}
{{- end -}}
{{- end -}}

{{/* The CloudNativePG Cluster's name. */}}
{{- define "micold.cnpgName" -}}
{{- printf "%s-db" (include "micold.fullname" .) -}}
{{- end -}}

{{/*
The Secret that holds the database URL: CloudNativePG's app Secret `<cluster>-app` (key `uri`), else
the given one, else the chart's Postgres (key `url`).
*/}}
{{- define "micold.databaseSecret" -}}
{{- if .Values.cloudnativepg.enabled -}}{{ printf "%s-app" (include "micold.cnpgName" .) }}
{{- else -}}{{ default (printf "%s-postgres" (include "micold.fullname" .)) .Values.database.existingSecret }}
{{- end -}}
{{- end -}}

{{/* The key of the database Secret that holds the URL. */}}
{{- define "micold.databaseSecretKey" -}}
{{- if .Values.cloudnativepg.enabled -}}uri{{- else -}}url{{- end -}}
{{- end -}}

{{/*
A hostPath volume source for one subdirectory of hostData.path (#2071, the local kind stack):
include "micold.hostData" (list . "postgres"). Empty when hostData.path is unset. type: Directory
makes a missing directory a visible pod error rather than a silent root-owned create.
*/}}
{{- define "micold.hostData" -}}
{{- $ctx := index . 0 -}}
{{- with $ctx.Values.hostData.path -}}
hostPath:
  path: {{ printf "%s/%s" (trimSuffix "/" .) (index $ 1) }}
  type: Directory
{{- end -}}
{{- end -}}

{{/* Whether the data volume is a PVC: persistence on, not the seeded `volume` breakage, and no hostData.path (or hostData.bindClaims, whose PersistentVolumes bind the claim to the host directory: #2657). */}}
{{- define "micold.persistent" -}}
{{- if and .Values.state.persistence.enabled (ne .Values.testing.breakage "volume") (or (not .Values.hostData.path) .Values.hostData.bindClaims) -}}true{{- end -}}
{{- end -}}

{{/*
Where daemon <i>'s directory (daemon.toml, catalog, clones) is inside its containers. On the
persistent claim it is `daemon-<i>` under the whole data volume mounted at /var/lib/micold-daemons,
created by the seed init container (a subPath mount would be root-owned and unwritable by UID 65532).
Otherwise a volume of its own at /var/lib/micold-daemon.
*/}}
{{- define "micold.daemonDir" -}}
{{- if include "micold.persistent" (index . 0) -}}{{ printf "/var/lib/micold-daemons/daemon-%d" (int (index . 1)) }}{{- else -}}/var/lib/micold-daemon{{- end -}}
{{- end -}}

{{/* The volumeMount of daemon <i>'s directory, for its seed init container and its sidecar. */}}
{{- define "micold.daemonMount" -}}
{{- if include "micold.persistent" (index . 0) -}}
- name: data
  mountPath: /var/lib/micold-daemons
{{- else -}}
- name: daemon-{{ index . 1 }}
  mountPath: /var/lib/micold-daemon
{{- end -}}
{{- end -}}

{{/*
#2456: how the daemons run. `pod` (the default, #2492) runs each in a StatefulSet pod of its own, dialling the link Service over mTLS; `sidecar` puts `daemons.count` of them in the orchestrator
pod beside its socket. The number of sidecars: 0 in `pod` mode.
*/}}
{{- define "micold.sidecarCount" -}}
{{- if eq .Values.daemons.mode "pod" -}}0{{- else -}}{{ .Values.daemons.count }}{{- end -}}
{{- end -}}

{{/* Fails the render when `daemons.mode` is not usable. Included by the daemon StatefulSet. */}}
{{- define "micold.daemonPodChecks" -}}
{{- if not (has .Values.daemons.mode (list "sidecar" "pod")) -}}
{{- fail (printf "daemons.mode=%s is not supported: use sidecar or pod" .Values.daemons.mode) -}}
{{- end -}}
{{- if eq .Values.daemons.mode "pod" -}}
{{- if gt (int .Values.daemons.count) 0 -}}
{{- if not .Values.link.enabled -}}
{{- fail "daemons.mode=pod needs link.enabled=true: the daemon pods dial the orchestrator's link Service over mTLS" -}}
{{- end -}}
{{- if not .Values.orchestrator.enroll.enabled -}}
{{- fail "daemons.mode=pod needs orchestrator.enroll.enabled=true: the daemon pods get their client certificate from the enrollment listener" -}}
{{- end -}}
{{- if not .Values.daemons.enroll.tokenSecret -}}
{{- fail "daemons.mode=pod needs daemons.enroll.tokenSecret: a Secret with one enrollment token per daemon, key token-<ordinal>" -}}
{{- end -}}
{{- if not .Values.daemons.enroll.caSha256 -}}
{{- fail "daemons.mode=pod needs daemons.enroll.caSha256: the SHA-256 of the orchestrator CA certificate the daemons pin" -}}
{{- end -}}
{{- if not .Values.daemons.image -}}
{{- fail "daemons.mode=pod needs daemons.image: the enroll init container needs a shell, which the orchestrator image does not have (Dockerfile.orchestrator --target daemon)" -}}
{{- end -}}
{{- end -}}
{{- end -}}
{{- end -}}

{{/*
The pod security context every component uses (US1-1). Not a value: it cannot be weakened, except
by the test-only seeded breakage `testing.breakage=user` (root), which the e2e suite must catch.
*/}}
{{- define "micold.podSecurityContext" -}}
{{- if eq .Values.testing.breakage "user" -}}
runAsNonRoot: false
runAsUser: 0
runAsGroup: 0
{{- else -}}
runAsNonRoot: true
runAsUser: 65532
runAsGroup: 65532
{{- end }}
fsGroup: 65532
seccompProfile:
  type: RuntimeDefault
{{- end -}}

{{- define "micold.containerSecurityContext" -}}
{{- if eq .Values.testing.breakage "user" -}}
runAsNonRoot: false
runAsUser: 0
runAsGroup: 0
{{- else -}}
runAsNonRoot: true
runAsUser: 65532
runAsGroup: 65532
{{- end }}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
capabilities:
  drop:
    - ALL
{{- end -}}

{{/*
Whether the orchestrator gets a daemon.toml (`--config`): for state.mode=postgres ([database]), an
[auth] table (#1733 M2, or a signing key file, #1740), the link listener (#1740 [link_listener]) or
a [limits] value other than the built-in default (#1742; the defaults need no file). Non-empty text
means yes.
*/}}
{{- define "micold.orchestratorConfig" -}}
{{- $rate := dig "limits" "sessionRequestsPerSecond" 20 .Values.orchestrator | toString -}}
{{- $burst := dig "limits" "sessionRequestBurst" 100 .Values.orchestrator | toString -}}
{{- $upgrades := dig "limits" "upgradesPerMinute" 60 .Values.orchestrator | toString -}}
{{- $linkBytes := dig "limits" "linkBytesPerSecond" 33554432 .Values.orchestrator | int64 | toString -}}
{{- if or (eq .Values.state.mode "postgres") .Values.orchestrator.auth.config .Values.orchestrator.signingKey.secret .Values.link.enabled (ne $rate "20") (ne $burst "100") (ne $upgrades "60") (ne $linkBytes "33554432") -}}yes{{- end -}}
{{- end }}

{{/*
FR-016: the client API Service (and any route to it) exists only with the API enabled, bound to
every pod address and a sign-in provider configured. The schema enforces the same for a route.
*/}}
{{- define "micold.apiExposed" -}}
{{- if and .Values.orchestrator.api.enabled .Values.orchestrator.api.bindAll .Values.orchestrator.auth.config -}}true{{- end -}}
{{- end }}

{{/* The `[auth]` table's keys that must precede `orchestrator.auth.config` (its subtables hold the rest). */}}
{{- define "micold.authKeys" -}}
{{- with .Values.orchestrator.auth.bootstrapCodeFile }}
bootstrap_code_file = {{ . | quote }}
{{- end }}
{{- if .Values.orchestrator.signingKey.secret }}
signing_key_file = "/etc/micold/signing/signing-key.pem"
{{- end }}
{{- end }}

{{/* The enrollment certificate's public URL: the value, else the in-cluster enroll Service. */}}
{{- define "micold.enrollPublicUrl" -}}
{{- default (printf "https://%s-orchestrator-enroll.%s.svc:8444" (include "micold.fullname" .) .Release.Namespace) .Values.orchestrator.enroll.publicUrl -}}
{{- end }}

{{/* The digest-pinned busybox of the chart's init containers (distroless has no shell). */}}
{{- define "micold.busybox" -}}
docker.io/library/busybox:1.37.0@sha256:a7dbc319b1438115a207e11930dc4bb3e643dcb3ec0bdd694bb36cd8fad289ec
{{- end }}

{{/* The link listener's TLS Secret: the one certManager.link writes when it is enabled (it replaces link.tls.secret), else link.tls.secret. */}}
{{- define "micold.linkTlsSecret" -}}
{{- if .Values.certManager.link.enabled -}}{{ default (printf "%s-link-tls" (include "micold.fullname" .)) .Values.certManager.link.secretName }}
{{- else -}}{{ .Values.link.tls.secret }}
{{- end -}}
{{- end }}

{{/* The gateway/ingress host's Certificate Secret. */}}
{{- define "micold.gatewayTlsSecret" -}}
{{- default (printf "%s-gateway-tls" (include "micold.fullname" .)) .Values.certManager.gateway.secretName -}}
{{- end }}

{{/*
Fail when a CRD is not installed (capabilityChecks): include "micold.requireCRD" (list . "<group>/<version>/<Kind>" "<what>" "<values key>").
*/}}
{{- define "micold.requireCRD" -}}
{{- $root := index . 0 -}}
{{- if and $root.Values.capabilityChecks (not ($root.Capabilities.APIVersions.Has (index . 1))) -}}
{{- fail (printf "%s is enabled but %s is not installed in the cluster (the CRD %s was not found); install it, or set capabilityChecks=false when rendering without a cluster" (index . 3) (index . 2) (index . 1)) -}}
{{- end -}}
{{- end }}

{{/* The `rules` backends: the API paths, then the web UI at / when web.enabled. Neither routes the ops port. */}}
{{- define "micold.apiPaths" -}}
- /api
- /auth
{{- end }}

{{/* The gateway.* prerequisites of the HTTPRoute (FR-004). */}}
{{- define "micold.gatewayChecks" -}}
{{- if .Values.gateway.enabled -}}
{{- include "micold.requireCRD" (list . "gateway.networking.k8s.io/v1/HTTPRoute" "the Gateway API HTTPRoute" "gateway.enabled") -}}
{{- if not .Values.gateway.host -}}{{- fail "gateway.enabled needs gateway.host" -}}{{- end -}}
{{- if not .Values.gateway.parentRefs -}}{{- fail "gateway.enabled needs gateway.parentRefs (the Gateway the route attaches to)" -}}{{- end -}}
{{- end -}}
{{- end }}

{{/* The Certificate's dnsNames of the gateway and ingress hosts. */}}
{{- define "micold.routeHosts" -}}
{{- $hosts := list -}}
{{- if and .Values.gateway.enabled .Values.gateway.host -}}{{- $hosts = append $hosts .Values.gateway.host -}}{{- end -}}
{{- if and .Values.ingress.enabled .Values.ingress.host -}}{{- $hosts = append $hosts .Values.ingress.host -}}{{- end -}}
{{- join "\n" ($hosts | uniq) -}}
{{- end }}

{{/* One NetworkPolicy peer from a {namespaceSelector, podSelector} value (one list item). */}}
{{- define "micold.npPeer" -}}
{{- with .namespaceSelector }}
- namespaceSelector:
    {{- toYaml . | nindent 4 }}
  {{- with $.podSelector }}
  podSelector:
    {{- toYaml . | nindent 4 }}
  {{- end }}
{{- else }}
{{- with .podSelector }}
- podSelector:
    {{- toYaml . | nindent 4 }}
{{- end }}
{{- end }}
{{- end }}

{{/* The networkPolicy.* prerequisites (FR-006): the peers whose port is in use must be named. */}}
{{- define "micold.networkPolicyChecks" -}}
{{- $np := .Values.networkPolicy -}}
{{- if and (include "micold.apiExposed" .) (not (or $np.gateway.namespaceSelector $np.gateway.podSelector)) -}}
{{- fail "networkPolicy.enabled needs networkPolicy.gateway (a namespaceSelector or podSelector of the gateway or ingress controller) for the API port" -}}
{{- end -}}
{{- if and .Values.web.enabled (not (or $np.gateway.namespaceSelector $np.gateway.podSelector)) -}}
{{- fail "networkPolicy.enabled needs networkPolicy.gateway (a namespaceSelector or podSelector of the gateway or ingress controller) for the web port" -}}
{{- end -}}
{{- if and .Values.ops.enabled (not (or $np.monitoring.namespaceSelector $np.monitoring.podSelector)) -}}
{{- fail "networkPolicy.enabled needs networkPolicy.monitoring (a namespaceSelector or podSelector of Prometheus) for the ops port; set ops.enabled=false to close it" -}}
{{- end -}}
{{- if and (eq .Values.state.mode "postgres") .Values.database.existingSecret (not (or $np.database.cidr $np.database.podSelector $np.database.namespaceSelector)) -}}
{{- fail "networkPolicy.enabled with database.existingSecret needs networkPolicy.database (a cidr, a podSelector or a namespaceSelector): the policy cannot read the Secret's URL" -}}
{{- end -}}
{{- end }}

{{/*
#1957: the orchestrator pod's ServiceAccount when it has one: the provisioner's (one pod, one
account), else the Edge controller's. Empty when neither is on.
*/}}
{{- define "micold.orchestratorServiceAccount" -}}
{{- if include "micold.provisionerOn" . -}}
{{- printf "%s-provisioner" (include "micold.fullname" .) -}}
{{- else if .Values.orchestrator.edgeController.enabled -}}
{{- printf "%s-orchestrator" (include "micold.fullname" .) -}}
{{- end -}}
{{- end }}

{{/* The sessions namespace the provisioner creates pods in: the value, else the release namespace. */}}
{{- define "micold.provisionerNamespace" -}}
{{- default .Release.Namespace .Values.provisioner.namespace -}}
{{- end }}

{{/*
#2689 T035 (D4): the first unmet prerequisite of the provisioner, "" when none. A crd backend
also needs the listener and a CA the listener trusts on the enroll Service: the orchestrator's
generated CA never leaves its data volume, so a Secret must hold it.
*/}}
{{- define "micold.provisionerMissing" -}}
{{- if ne .Values.state.mode "postgres" -}}
provisioner.enabled needs state.mode=postgres (the provisioned daemons are kept in the SQL store)
{{- else if not .Values.orchestrator.enroll.enabled -}}
provisioner.enabled needs orchestrator.enroll.enabled=true: without the enrollment listener the orchestrator has no CA service and offers no kind
{{- else if not .Values.link.enabled -}}
provisioner.enabled needs link.enabled=true: the provisioned daemon pods dial the orchestrator's link Service
{{- else if eq .Values.provisioner.backend "crd" -}}
{{- if not .Values.listener.enabled -}}
provisioner.backend=crd needs listener.enabled=true: without the listener no DaemonInstance is ever reconciled
{{- else if not (include "micold.listenerCaSecret" .) -}}
provisioner.backend=crd needs orchestrator.ca.secret or listener.caSecret: the listener must trust the orchestrator CA on the enroll Service, and a generated CA never leaves the orchestrator's data volume
{{- else if not .Values.daemons.image -}}
{{- range $name, $t := .Values.daemonTemplates -}}
{{- if not $t.image -}}
provisioner.backend=crd needs daemons.image or daemonTemplates.{{ $name }}.image: the daemon pod's enroll step and the daemon need a shell and git, which the orchestrator image does not have (Dockerfile.orchestrator --target daemon)
{{- break -}}
{{- end -}}
{{- end -}}
{{- end -}}
{{- end -}}
{{- end }}

{{/*
#1957/#2689 T035 (D4): "true" when the provisioner's objects render. provisioner.enabled null (the
default) is on when every prerequisite holds and else skipped (NOTES.txt warns); an explicit true
fails the render on the first unmet one; false is off (SC-004). An unknown backend always fails.
*/}}
{{- define "micold.provisionerOn" -}}
{{- $e := .Values.provisioner.enabled -}}
{{- if or $e (kindIs "invalid" $e) -}}
{{- if not (has .Values.provisioner.backend (list "crd" "pod")) -}}{{ fail (printf "provisioner.backend must be crd or pod, not %q" .Values.provisioner.backend) }}{{- end -}}
{{- $missing := include "micold.provisionerMissing" . -}}
{{- if and $missing $e -}}{{ fail $missing }}{{- end -}}
{{- if not $missing -}}true{{- end -}}
{{- end -}}
{{- end }}

{{/* #2689: "true" when the crd backend's objects render (provisioner on, backend crd) (FR-013). */}}
{{- define "micold.crdBackend" -}}
{{- if and (include "micold.provisionerOn" .) (eq .Values.provisioner.backend "crd") -}}true{{- end -}}
{{- end }}

{{/* #2689: the daemon image the listener and the DaemonTemplates default to. */}}
{{- define "micold.daemonImage" -}}
{{- default (include "micold.image" (list . .Values.image)) .Values.daemons.image -}}
{{- end }}

{{/* #2689: the listener credential Secret: the existing one, else the chart's. */}}
{{- define "micold.listenerCredentialSecret" -}}
{{- default (printf "%s-listener-credential" (include "micold.fullname" .)) .Values.listener.credential.existingSecret -}}
{{- end }}

{{/* #2689: the Secret with the orchestrator CA (key ca.crt) the listener trusts; "" for none. */}}
{{- define "micold.listenerCaSecret" -}}
{{- default .Values.orchestrator.ca.secret .Values.listener.caSecret -}}
{{- end }}

{{/* The in-cluster URL provisioned daemons dial: provisioner.advertiseUrl, else the link Service. */}}
{{- define "micold.provisionAdvertiseUrl" -}}
{{- default (printf "https://%s-orchestrator-link.%s.svc:%d" (include "micold.fullname" .) .Release.Namespace (int .Values.link.port)) .Values.provisioner.advertiseUrl -}}
{{- end }}

{{/* A Kubernetes cpu quantity ("500m", "2", "0.5") as whole millicpus. */}}
{{- define "micold.milli" -}}
{{- $q := toString . -}}
{{- if hasSuffix "m" $q -}}{{ int64 (trimSuffix "m" $q) }}{{- else -}}{{ int64 (mulf (float64 $q) 1000) }}{{- end -}}
{{- end }}

{{/* A Kubernetes memory quantity ("8Gi", "512Mi", "1G", "1073741824") as bytes. */}}
{{- define "micold.bytes" -}}
{{- $q := toString . -}}
{{- $units := dict "Ki" 1024 "Mi" 1048576 "Gi" 1073741824 "Ti" 1099511627776 "K" 1000 "M" 1000000 "G" 1000000000 "T" 1000000000000 -}}
{{- $n := int64 $q -}}
{{- range $u, $m := $units -}}
{{- if and (hasSuffix $u $q) (or (eq (len $u) 2) (not (hasSuffix "i" $q))) -}}{{- $n = mul (int64 (trimSuffix $u $q)) (int64 $m) -}}{{- end -}}
{{- end -}}
{{ $n }}
{{- end }}
