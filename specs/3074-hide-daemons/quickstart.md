# Quickstart: 3074

## A. Automated

```sh
export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"
scripts/dev/build-lock.sh cargo test -p micold-core upkeep            # the rules of data-model.md
scripts/dev/build-lock.sh cargo test -p micold-core registry          # seen
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test crd_provisioner --test provisioning_pod \
  --test provisioning_supervisor --test provisioned_store             # volumes, retries, a late link
scripts/dev/build-lock.sh cargo test -p micold-orchestrator user_daemon   # fresh install, end to end
pnpm --filter @micold/client test && pnpm --filter @micold/client exec eslint .
pnpm --filter @micold/client exec playwright test settings.spec.ts no-daemon.spec.ts
! rg -nU 'Settings\s*(>|→|›)\s*\**Daemons' docs deploy README.md   # SC-002, docs
```

Expected: all pass; the last command prints nothing.

## B. By hand (local stack, a new cluster)

1. Bring the stack up with `scripts/local-stack/local-stack.sh` and sign in at once. The desk says that it waits for
   Micold's workspace; within 5 minutes and without a reload it is usable. Add a project, start a session. (SC-001)
2. `/settings?section=daemons` opens Settings at Account. No role sees a Daemons section.
3. Set the default template's image to one that does not exist and remove the daemon through the API. The client shows
   the failure with its cause. Put the image back: within 15 minutes the client is usable again.
4. Stop the daemon through the API. It stays stopped, no other is made, and the client says that none is connected. Start
   it through the API: its projects are there.
5. Screenshots of the three states: desk, Add project and New session, wide and 390 px, light and dark.

## Results

- **A**: the crates' tests passed in the M1 and M2 units, and `fleet_upkeep`, `upkeep`, `user_daemon`, `provisioning_supervisor`
  and the client's `noDaemon` and Settings tests again at the close. Four `micold-core` tests fail for root in the session and
  not in CI. The search of the docs prints nothing.
- **B**: not done by hand, as the session has no cluster. Step 1 is row L16 of `scripts/e2e/e2e-kind-local.sh`. Steps 2 to 4 are
  covered by `settings.spec.ts` and `no-daemon.spec.ts`
  against the mock, and by the orchestrator's `upkeep` tests with a fake cluster. The
  screenshots of step 5 were made for the UI review.
