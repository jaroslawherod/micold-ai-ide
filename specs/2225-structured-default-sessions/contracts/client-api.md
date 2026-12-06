# Client API `create_session`
`structured`: optional boolean. Omitted ⇒ table in data-model.md; `false` ⇒ terminal; non-boolean ⇒ `bad_request` with reason. `permission_mode` absent with resolved Structured Claude ⇒ Auto (when `permission-auto/1`), else Default; never Bypass.
