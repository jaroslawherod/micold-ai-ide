# Contract: client API additions

The client API's Rust types in `crates/micold-core/src/client_api/messages.rs` are the source;
`scripts/api-types.sh` regenerates `packages/protocol/schema/client-api.schema.json` and
`packages/protocol/src/generated/client-api.ts`; `-- --check` fails CI when stale. All additions are
optional fields or new variants, so an older client still works.

## Snapshot

`Project { id, daemon_id, name, clone, identity }` (`identity`: string, the daemon's
`ProjectIdentity`; `#[serde(default)]` empty from an orchestrator that predates it).

## Registry

```
RegistryProject {
  ...existing...,
  default_prompt: Option<String>,      // null: the daemon-wide default applies
  default_prompt_max: u32,             // MAX_PROJECT_PROMPT_CHARS, so the page shows the limit
}
ProjectPatch { ...existing..., default_prompt: Option<Option<String>> }   // Some(None) clears
```

`update_project` refusals for `default_prompt` carry the same reason strings as the daemon-wide
default (`TemplateError` Display) plus `too_long`; nothing is stored on a refusal.

## New request: `delete_project`

```
request  { type: "delete_project", project: ProjectIdentity, remove_credentials: [string] }
answer   project_registry { projects }                  // the list after the delete
refused  still_placed                                    // it has a placement
refused  credentials_changed { names: [string] }         // remove_credentials != credentials mapped only to it
refused  unknown_project
```

Authorised as `update_project` is (FR-024). Audited `project.deleted` with the identity and the
credential names, never a value.

## Unchanged and used by M4

`list_upstream_credentials`, `add_upstream_credential`, `replace_upstream_credential`,
`remove_upstream_credential`, `map_project_upstreams`. No answer carries a value, only `saved`.

## Prefill

`render_prompt_template` keeps its request and answer; it renders the project's `default_prompt`
when set, else the daemon's template. The project is found in the catalog; its identity is
`ProjectSnapshot.identity`; the prompt is read from `SqlProjectStore` by that identity through
`spawn_blocking`; either template goes through `render_text` with the same `WorktreeFacts`.

## Mock

`packages/protocol/src/mock/index.ts` implements `deleteProject`, `defaultPrompt`, the registry
following mock add and forget, and the same refusals, so jest and Playwright run the same cases as
the real stack; `packages/protocol/tests` compares the two.
