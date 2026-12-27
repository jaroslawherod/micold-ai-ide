//! The `policy` suite (#1740 M5, T046, US4-1, US4-2): the chart's NetworkPolicies enforced by Calico on
//! kind. Run by scripts/e2e/e2e-kind-policy.sh, not scripts/e2e/e2e-kind.sh, against a release installed
//! with chart `deploy/environments/policy/micold.yaml` (the daemon pods' policy #3015, egress, then ingress). Skips unless `MICOLD_E2E=1`.
//!
//! A probe is a pod carrying the labels of the pod under test (egress: the orchestrator's, so the
//! policy selects it) or sitting in a namespace (ingress); `nc -z -w 3` from it says open or not. An
//! open port proves the listener is up, so a closed one is the policy and not a dead server.

mod daemons;
mod egress;
mod ingress;
