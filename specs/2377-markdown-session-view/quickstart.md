# Quickstart: validate markdown in the structured session view

## Prerequisites

`pnpm install` at the repository root (adds `marked`, `lowlight`, `highlight.js` to
`@micold/client`).

## Automated

| Check | Command | Expect |
|---|---|---|
| Unit and component tests | `pnpm --filter @micold/client test -- tests/markdown tests/transcript` | all pass, including the existing markdown tests (FR-015) |
| Hostile corpus (SC-002) | part of `tests/markdown` | zero `md-link` for unsafe schemes, no `Image`, HTML shown literally |
| Streaming (SC-003, SC-007) | part of `tests/markdown` | no complete block remounts; one highlight call per closed fence |
| Reuse (SC-004) | part of `tests/markdown` | updating 1 of 500 messages renders 0 of the other 499 |
| Speed (SC-005) | part of `tests/markdown` | median update cost new <= 1.2 x legacy (`perf.test.tsx`, `perfLarge.test.tsx`, one jest process each) |
| Three engines | `pnpm --filter @micold/client e2e -- markdown.spec.ts` | safe link opens a new page with no `window.opener`; unsafe link inert; copy shows feedback |
| Bundle | `pnpm --filter @micold/client web:export` before and after, gzip the JS bundles | growth <= 75 KB gzip |
| Merge gate | `mise run gate` | green |

## Manual (mock API)

1. `pnpm --filter @micold/client start:mock`, open a session.
2. Send a prompt containing a table, a task list, a nested list, `~~x~~`, a `javascript:` link, an
   image and a fenced `ts` block. Expect: your message and the echo render formatted; the
   `javascript:` link is plain text; the image shows alt text and a link; the code is colored and
   its copy button says *Copied.*
3. Paste a message of a few hundred KB (a long log in a fence plus paragraphs) and scroll the
   transcript: expect the page to stay responsive and the long lines to scroll inside the message.
4. Open the client over plain http on a LAN address and press copy: expect the *did not allow
   copying* message.
