# Operations as use cases

An operation of a product domain is one use case, in one file of that domain
(`crates/micold-orchestrator/src/<domain>/`; the coordinator's are in `coordination/operations/`).

The [constitution](https://github.com/jaroslawherod/micold-ai-ide/blob/main/.specify/memory/constitution.md),
Principle IX, makes these binding:

1. **Entry points only translate.** The web socket, the agent tools and the daemon link parse a request, call
   one use case and format the answer.
2. **A use case names only the interfaces it uses** (`host.rs` of its domain), so its test needs no daemon.
3. **Work that runs over time is a step function** in `micold-core`: state and observation in, new state and
   effects out.
4. **`platform` never imports a domain.** Only `runtime.rs` wires domains together.
5. **No interface for one caller and one implementation** unless a test needs to replace it.

## Refusals

A use case refuses with a reason and a sentence. A coordinator is never told a daemon's name, a host path or a
token's id: add a reason to `FIXED_REFUSALS` only when every place that raises it writes fixed text.

## Services

The orchestrator keeps one database. Each domain has a service over its own tables (`TokenService`,
`ProjectService`, `CoordinationService`, `UpstreamService`) and reads other domains through theirs. A change
that must be stored together is one transaction in one store.

## The import check

`scripts/checks/check-platform-imports.py` refuses a new domain import from a `platform` file. When you remove
one, run it with `--update`. Never add to its baseline by hand.
