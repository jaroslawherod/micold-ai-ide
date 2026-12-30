# Back up the certificate authority

The orchestrator runs its own certificate authority (CA). Every daemon trusts it. Lose the CA key and every
daemon has to be enrolled again.

The CA is in `<data_dir>/ca/` (`ca.key`, `ca.crt`), not in the database. In a cluster it comes from the
Secret `orchestrator.ca.secret`.

**Back up:** copy the whole `ca/` directory (or keep the Secret safe). Treat `ca.key` like a password. Back
up the database too.

**Restore:** put `ca/` back with the same modes (`0700` directory, `0600` key), restore a database from the
same time or later, and start the orchestrator.

**Lost or leaked:** remove `ca/`, start the orchestrator (a new CA is made) and enroll every daemon again.
