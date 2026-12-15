{{- define "micold-edge.fullname" -}}
{{- printf "%s-edge" .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{- define "micold-edge.labels" -}}
app.kubernetes.io/name: micold-edge
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" }}
{{- end -}}

{{- define "micold-edge.selectorLabels" -}}
app.kubernetes.io/name: micold-edge
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end -}}

{{/* The tunnel client image: repository:tag (tag defaults to appVersion), @digest when set. */}}
{{- define "micold-edge.image" -}}
{{- printf "%s:%s" .Values.image.repository (default .Chart.AppVersion .Values.image.tag) -}}
{{- with .Values.image.digest -}}@{{ . }}{{- end -}}
{{- end -}}

{{/* An MCP server image: repository:tag@digest. Pass (dict "i" .Values.images.grafana). */}}
{{- define "micold-edge.mcpImage" -}}
{{- printf "%s:%s@%s" .i.repository .i.tag .i.digest -}}
{{- end -}}

{{/* The namespaces the Kubernetes MCP server may read: the list, or the release namespace. */}}
{{- define "micold-edge.namespaces" -}}
{{- if .Values.kubernetes.namespaces -}}
{{- join "\n" .Values.kubernetes.namespaces -}}
{{- else -}}
{{- .Release.Namespace -}}
{{- end -}}
{{- end -}}

{{/*
Cross-field rules the JSON schema cannot say with a clear message. Included once from the
Deployment so a violation fails the whole render (no partial release).
*/}}
{{- define "micold-edge.validate" -}}
{{- if and .Values.kubernetes.clusterWide (not .Values.kubernetes.acknowledgeClusterWide) -}}
{{- fail "kubernetes.clusterWide=true needs kubernetes.acknowledgeClusterWide=true: a ClusterRole reads every namespace" -}}
{{- end -}}
{{- if .Values.grafana.enabled -}}
{{- if not .Values.grafana.url -}}{{- fail "grafana.url is required when grafana.enabled=true" -}}{{- end -}}
{{- if not .Values.grafana.tokenSecret -}}{{- fail "grafana.tokenSecret is required when grafana.enabled=true" -}}{{- end -}}
{{- end -}}
{{- if not (or .Values.grafana.enabled .Values.kubernetes.enabled) -}}
{{- fail "enable at least one of grafana.enabled and kubernetes.enabled" -}}
{{- end -}}
{{- end -}}

{{/* The MCP servers the tunnel client forwards to: name=url, comma-separated, loopback only. */}}
{{- define "micold-edge.upstreams" -}}
{{- $u := list -}}
{{- if .Values.grafana.enabled -}}{{- $u = append $u (printf "grafana=http://127.0.0.1:%d/mcp" (int .Values.ports.grafana)) -}}{{- end -}}
{{- if .Values.kubernetes.enabled -}}{{- $u = append $u (printf "kubernetes=http://127.0.0.1:%d/mcp" (int .Values.ports.kubernetes)) -}}{{- end -}}
{{- join "," $u -}}
{{- end -}}
