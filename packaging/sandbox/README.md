# The published daemon image

`ghcr.io/jaroslawherod/micold-daemon:<version>`: the session daemon, the AI command-line tools and the tools a
session calls. A daemon you run in the cluster yourself uses it (`deploy/examples/daemon-statefulset.yaml`),
and an image of your own starts `FROM` it ([user guide](../../docs/admin-guide/kubernetes-daemons.md#building-your-own-daemon-image)).
The directory keeps the name of the removed container sandbox (#2492).

The local stack and the kind jobs build another image, `packaging/orchestrator/Dockerfile --target daemon`,
which keeps the daemon at `/micold-daemon`, where the orchestrator's pods run it. This one keeps it in
`/usr/local/bin`.

## Build

The image needs a **Linux** `micold-daemon` binary and the flow framework, `flow/`, beside the `Containerfile`:

```sh
cargo build --release -p micold-orchestrator --bin micold-daemon --target x86_64-unknown-linux-gnu
cp target-shared/x86_64-unknown-linux-gnu/release/micold-daemon packaging/sandbox/
rm -rf packaging/sandbox/flow && cp -R flow packaging/sandbox/flow
docker build -t micold-daemon:dev -f packaging/sandbox/Containerfile packaging/sandbox/
```

## Publish

Publishing is the release's job, not a hand step. The `image` and `image-manifest` jobs in
`.github/workflows/release.yml` build it for amd64 and arm64 on every release, check that the tag matches
`[workspace.package] version`, and push:

```
ghcr.io/jaroslawherod/micold-daemon:<version>          # multi-architecture
ghcr.io/jaroslawherod/micold-daemon:<version>-amd64    # the halves, kept for reproductions
ghcr.io/jaroslawherod/micold-daemon:<version>-arm64
```

Only immutable version tags are pushed. The package is public because the workflow of this public repository
pushes it with `GITHUB_TOKEN`. To check it, ask with an anonymous token:

```sh
tok=$(curl -s 'https://ghcr.io/token?scope=repository:jaroslawherod/micold-daemon:pull&service=ghcr.io' \
      | jq -r .token)
curl -sI -H "Authorization: Bearer $tok" \
     https://ghcr.io/v2/jaroslawherod/micold-daemon/manifests/0.12.0   # 200
```
