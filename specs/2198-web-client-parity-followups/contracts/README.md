# Contracts: #2198

No API, protocol or schema change. The daemon's needs-update terminal refusal is a plain `refused`
without a `reason`; the client derives the note from the snapshot's daemon status `"needs-update"`.
The terminal WebSocket contract (`specs/2061-web-desktop-parity/contracts/terminal-ws.md`) is
consumed as is, including resuming a stream from `next`.
