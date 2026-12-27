# Plan drift, M11

Checked at `fbb75eeaf`, after #3055 (Kubernetes is the only runtime) and #3039 (the bottom of the main screen).

| Path | Task | Reason |
|---|---|---|
| every existing path of T080 to T097 | all | still there: #3055 removed the container sandbox, SSH and the sidecar, none of which a task of delivery 2 names. The daemon's own `[startup]` script (`daemon/platform/startup_script.rs`) stays |
| `crates/micold-core/src/access/redact.rs` | T081 | its test for a known token is used by `credential_shape.rs` |
| `crates/micold-core/src/access/mod.rs` | T081 | the new module |
