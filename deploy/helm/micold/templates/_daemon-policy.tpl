{{/*
The network policy of the daemon pods (#3015, specs/3015-pod-network-policy/contracts/chart-values.md), used by
daemon-networkpolicy.yaml and NOTES.txt.
*/}}

{{/* networkPolicy.daemons as JSON. The values of a release from before it have no such key: that reads as off. */}}
{{- define "micold.daemonPolicy" -}}
{{- .Values.networkPolicy.daemons | default dict | toJson -}}
{{- end }}

{{/* "true" when the daemon policy is on. */}}
{{- define "micold.daemonPolicyOn" -}}
{{- if (include "micold.daemonPolicy" . | fromJson).enabled -}}true{{- end -}}
{{- end }}

{{/*
What stays closed on port 443, as a JSON list: the private ranges, the carrier-grade range and the link-local one with the cloud
metadata address, whatever the values say (FR-005), then the IPv4 ranges of networkPolicy.clusterCIDRs. Kubernetes refuses an IPv6
range in the `except` of an IPv4 one, and no rule opens IPv6.
*/}}
{{- define "micold.daemonPolicyBlocked" -}}
{{- $blocked := list "10.0.0.0/8" "172.16.0.0/12" "192.168.0.0/16" "100.64.0.0/10" "169.254.0.0/16" -}}
{{- range .Values.networkPolicy.clusterCIDRs -}}
{{- if not (contains ":" .) -}}{{- $blocked = append $blocked . -}}{{- end -}}
{{- end -}}
{{- $blocked | uniq | toJson -}}
{{- end }}
