// The owner's changes to the DaemonTemplates of a local stack (#3161), as chart values that keep them over an upgrade.
// stdin: `kubectl get daemontemplates -o json --show-managed-fields`; stdout: the values as JSON, or nothing.
// A field is the owner's when a field manager other than Helm holds it (`kubectl edit`): Helm's server-side apply
// refuses to change such a field, and applying the value it already has is no conflict.
import { readFileSync } from "node:fs";

const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

// merge <values> <the value in the cluster> <its managedFields node>: a map is walked, anything else is taken whole.
function merge(into, live, fields) {
  for (const [key, child] of Object.entries(fields)) {
    if (!key.startsWith("f:")) continue;
    const name = key.slice(2);
    if (!(name in live)) continue;
    if (isMap(live[name]) && Object.keys(child).some((k) => k.startsWith("f:"))) {
      merge((into[name] ??= {}), live[name], child);
    } else {
      into[name] = live[name];
    }
  }
}

const values = {};
for (const item of JSON.parse(readFileSync(0, "utf8")).items ?? []) {
  const managers = item.metadata.managedFields ?? [];
  // A template the chart did not make is not one of the release's values.
  if (!managers.some((m) => m.manager === "helm")) continue;
  const owned = {};
  for (const m of managers) {
    if (m.manager === "helm" || m.subresource) continue;
    merge(owned, item.spec, m.fieldsV1?.["f:spec"] ?? {});
  }
  // A limit the owner removed while editing the request has no owner: without `null` here the chart's limit would
  // come back under the edited request, which Kubernetes refuses when the request is higher.
  for (const [role, resources] of Object.entries(owned.roles ?? {})) {
    for (const [resource, value] of Object.entries(resources)) {
      if (!("limits" in (item.spec.roles[role][resource] ?? {}))) value.limits = null;
    }
  }
  // The chart writes `workerLimits` into every template from one value of its own.
  const { workerLimits, ...template } = owned;
  if (workerLimits) Object.assign((values.workerLimits ??= {}), workerLimits);
  if (Object.keys(template).length) (values.daemonTemplates ??= {})[item.metadata.name] = template;
}
if (Object.keys(values).length) console.log(JSON.stringify(values));
