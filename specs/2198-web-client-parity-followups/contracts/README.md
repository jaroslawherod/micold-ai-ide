# Contracts: #2198

No API, protocol or schema change. The terminal WebSocket refusal shape `{code, reason?}`
(`specs/2061-web-desktop-parity/contracts/terminal-ws.md`) is consumed as is. `needs_update` is an
existing daemon `ErrorKind` reason; the client only maps it to a note.
