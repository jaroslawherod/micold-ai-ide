# Quickstart: Agents M1

## A. Automated

1. `mise run test-core` (env defaults, names, frames, CRD snapshot).
2. `scripts/tests/chart-edge-*.test.sh` (rendered kinds, no Service/Ingress, read-only RBAC, required values).
3. Kind: install control site (`deploy/helm/micold`) and edge (`deploy/helm/micold-edge`), then `cargo test -p micold-e2e --test edge` (needs docker/podman; off by default). Expect: Edge online < 60 s (SC-001); pods listed through the edge Kubernetes MCP, write denied (SC-003); link drop and return (SC-005); `token_absence` passes (SC-002); control-site restart requires sign-in (SC-004).

## B. Visual pass (Chromium, Firefox, WebKit)

1. Open a control site with an empty credential volume; the web terminal shows the sign-in guide; click Sign in; the CLI prints a URL; paste the code (keyboard paste and context-menu paste work in all three).
2. Delete the orchestrator/daemon pod; reload; the guide shows again.
3. Switch the UI language; every guide string translates.

## C. By hand

`kubectl apply -f edge.yaml` (an `Edge`), mint a token (`docs/user-guide/edge.md`), `helm install micold-edge ... --set enrollment.secretName=...`; `kubectl get edge` shows `Online`; inspect `kubectl -n <edge-ns> get svc,ingress` returns nothing.
