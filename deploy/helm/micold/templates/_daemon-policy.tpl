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

{{/* "true" when the text is an IPv4 or IPv6 address range. */}}
{{- define "micold.isCIDR" -}}
{{- $octet := "(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])" -}}
{{- $v4 := printf "(%s[.]){3}%s/(3[0-2]|[12]?[0-9])" $octet $octet -}}
{{- $h := "[0-9A-Fa-f]{1,4}" -}}
{{- $v6 := list (printf "(%s:){7}%s" $h $h) (printf "(%s:){1,7}:" $h) (printf ":((:%s){1,7}|:)" $h) -}}
{{- range $n := list 1 2 3 4 5 6 -}}
{{- $v6 = append $v6 (printf "(%s:){1,%d}(:%s){1,%d}" $h $n $h (sub 7 $n)) -}}
{{- end -}}
{{- if regexMatch (printf "^(%s|(%s)/(12[0-8]|1[01][0-9]|[1-9]?[0-9]))$" $v4 (join "|" $v6)) . -}}true{{- end -}}
{{- end }}

{{/*
One egress rule for each entry of networkPolicy.daemons.exceptions, as YAML list items; nothing for an empty list. An entry that would
open more than it says, or nothing, fails with its place in the list and the fault (FR-008): a rule without `to` or without `ports`
opens everything. The schema closes the keys.
*/}}
{{- define "micold.daemonPolicyExceptions" -}}
{{- range $i, $e := (include "micold.daemonPolicy" . | fromJson).exceptions -}}
{{- $at := printf "networkPolicy.daemons.exceptions[%d]" $i -}}
{{- if and $e.cidr $e.podLabels -}}{{- fail (printf "%s: cidr and podLabels do not go together: write two entries" $at) -}}{{- end -}}
{{- if not (or $e.cidr $e.podLabels) -}}{{- fail (printf "%s: needs a destination: cidr or podLabels" $at) -}}{{- end -}}
{{- if and $e.cidr $e.namespace -}}{{- fail (printf "%s: namespace goes only with podLabels" $at) -}}{{- end -}}
{{- if and $e.cidr (not (include "micold.isCIDR" $e.cidr)) -}}{{- fail (printf "%s: %s is not an address range such as 192.168.1.20/32" $at $e.cidr) -}}{{- end -}}
{{- if not $e.ports -}}{{- fail (printf "%s: needs at least one port" $at) -}}{{- end }}
- to:
    {{- if $e.cidr }}
    - ipBlock:
        cidr: {{ $e.cidr | quote }}
    {{- else }}
    - {{ with $e.namespace }}namespaceSelector:
        matchLabels:
          kubernetes.io/metadata.name: {{ . | quote }}
      {{ end }}podSelector:
        matchLabels:
          {{- toYaml $e.podLabels | nindent 10 }}
    {{- end }}
  ports:
    {{- range $p := $e.ports }}
    {{- if not (kindIs "map" $p) }}{{- $p = dict "port" $p }}{{- end }}
    {{- $port := int $p.port }}
    {{- $protocol := default "TCP" $p.protocol }}
    {{- if or (lt $port 1) (gt $port 65535) }}{{- fail (printf "%s: port %d is not allowed: a port is 1 to 65535" $at $port) }}{{- end }}
    {{- if not (has $protocol (list "TCP" "UDP")) }}{{- fail (printf "%s: protocol %s is not allowed: TCP or UDP" $at $protocol) }}{{- end }}
    - protocol: {{ $protocol }}
      port: {{ $port }}
      {{- if hasKey $p "endPort" }}
      {{- $end := int $p.endPort }}
      {{- if or (lt $end $port) (gt $end 65535) }}{{- fail (printf "%s: endPort %d is not allowed: it is port %d to 65535" $at $end $port) }}{{- end }}
      endPort: {{ $end }}
      {{- end }}
    {{- end }}
{{- end -}}
{{- end }}
