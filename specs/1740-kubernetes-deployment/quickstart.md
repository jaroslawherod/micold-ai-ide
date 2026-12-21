# Quickstart: #1740 (what an implementer runs)

## A. Render checks, no cluster (every milestone; in `mise run gate`)

```bash
mise run chart-check                      # helm lint + kubeconform over every ci/*.yaml, conformance
scripts/tests/chart-exposure.test.sh      # Services, HTTPRoute, Ingress, TLSRoute, Certificate renders and failures
scripts/tests/chart-secrets.test.sh       # secret files, schema rejects plain values, helm template has no secret
scripts/tests/chart-policy.test.sh        # NetworkPolicy, ServiceMonitor, CNPG renders
scripts/tests/chart-defaults.test.sh      # defaults render equals the committed golden file (SC-006)
cargo test -p micold-core --test main -- release_publishes_complete_sets
```

## B. Release workflow (M1)

Run the release workflow's image jobs on a test tag in a fork or with `workflow_dispatch` on a branch,
then:

```bash
cosign verify ghcr.io/<owner>/micold-orchestrator:<version> \
  --certificate-identity-regexp 'https://github.com/<owner>/micold-ai-ide/.github/workflows/release.yml@.*' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
docker buildx imagetools inspect ghcr.io/<owner>/micold-orchestrator:<version>   # lists linux/amd64 and linux/arm64
```

## C. kind end to end (M5)

```bash
scripts/e2e-kind-prod.sh                  # kind + Envoy Gateway + CNPG, installs ci/prod.yaml, runs the gateway suite
scripts/e2e-kind-policy.sh                # Calico cluster, the NetworkPolicy suite (US4)
```

Expected: sign-in, enrollment of the example daemon, a structured session through the gateway; pod
delete, both peers connected within 30 s; the secret scan prints `0 hits`. Needs #1742 merged.

## D. Examples and docs (M6)

```bash
kubectl apply -f deploy/examples/daemon-statefulset.yaml   # token Secret first, per the doc
docker compose -f deploy/examples/compose/compose.yaml up -d && curl -fsS localhost:9090/readyz
# then the docs link check CI already runs over docs/ (the task names it in M6)
```
