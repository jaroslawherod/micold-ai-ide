# Autopilot ledger: 2381 UI design rules

- **Kind**: feature
- **Supervised**: yes
- **Issue**: #2381
- **Phase**: M0+M1 (audit and mockups; no spec/plan unit)
- **Previous PR**: none

## Review rounds
None yet.

## Open escalation
Screenshots and PNG renders cannot be produced here: the sandbox lacks Chromium/Firefox system libraries
(`libglib-2.0`, `libnss3`, `libgbm`, `libatk`, ...). The classifier denied downloading the Debian packages into a private
library path. Needed: a browser that starts (install the libraries, or run `capture.mjs` and `render.mjs` elsewhere).

## Handover
Done: `audit/count.sh` + `audit/counts.txt`, `audit/capture.mjs`, `audit.md` (counts, candidates, no images),
`mockups/build.mjs` + `direction-{a,b,c}.html` + `index.html` + `README.md`, `mockups/render.mjs`.
Next: run `capture.mjs` and `render.mjs` with a working browser (needs `pnpm install` and `web:export:mock`), commit the
PNGs, one reviewer check that the images render, open the draft PR `docs: UI audit and design mockups (#2381)`, body ends `Refs #2381`.
