# Contract: Edge CRD

- Group `micold.dev`, version `v1`, kind `Edge`, plural `edges`, scope Namespaced, subresource `status`. Generated from `micold_core::edge::crd`; committed copy `deploy/helm/micold/crds/edge.yaml`; a test fails when they differ.
- Schema: data-model.md. `spec` is immutable for `metadata.name`; `spec.certificateRef` rejected by validation (`x-kubernetes-validations`: `!has(self.certificateRef)`).
- RBAC (control-site chart): the orchestrator ServiceAccount gets a namespaced `Role`: `edges` get/list/watch, `edges/status` get/patch/update. No `ClusterRole`. Human operators are not granted `edges/status` by the chart.
- Printer columns: `Customer`, `Phase`, `Last seen`, `Reason`.
- Controller: watches `Edge` in its namespace; patches status with server-side apply, field manager `micold-orchestrator`; ignores status written by anyone else on the next reconcile (overwrites).
