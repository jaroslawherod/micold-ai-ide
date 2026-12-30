# Contracts (#3160)

## Link (orchestrator to the coordinator's daemon)

`CoordinatorAreaFiles { req, coordinator, ask }`

| `ask` | answer |
|---|---|
| `list` | `listed { files: [{ path, size, editable }] }` |
| `read { path }` | `file { path, content?, version, editable }`; no `content` when too large or not text |
| `write { path, content, base? }` | `written { version }`, or `conflict { content?, version? }` and nothing written |

`base` absent means the file must not exist yet. `NotFound` `area_missing` or `file_missing`;
`InvalidInput` for a path that may not be served or written.

## Client API

`list_state_files {coordinator}`, `read_state_file {coordinator, path}`,
`write_state_file {coordinator, path, content, base?}`, `get_implementation_rules {project}`,
`set_implementation_rules {project, text, base?}`.
