# #3522 hand-over notes (delete before the PR)

Plan recorded with record_plan (phase IMPLEMENT). No stored-format change.

## Measured before (history: one real 918-event file repeated to the 5000-event cap, synthetic; Rust release; headless Chromium, mock feed, no network)
- daemon read+decode+restore+chunk+serialize: under 0.1 s total (5.0 MB file, 8.2 MB wire)
- orchestrator deserialize+transcribe+serialize: about 17 ms (569 entries, 1.9 MB to browser, 81% tool results)
- browser 569 entries: first paint 253-563 ms; 4x CPU throttle 1343-1542 ms
- browser 3000 entries, one message: 238-341 ms; 4x 1378-1930 ms; 79 entry elements, 2464 DOM nodes
- browser 3000 entries in 3 messages (today above 8 MiB): 433-581 ms then 665-819 ms more; 4x 1189-2011 then 1625-2555 ms; 359 entry elements, 14459 nodes

## Done
Daemon `more` flag (protocol 149); `open_transcript` tail/from, `transcript_opened.earlier`; `content::window`;
orchestrator collects all parts; schema regenerated; client (api, real, mock, stream, usage, Composer, TranscriptView);
tests: core window, daemon `more`, orchestrator ws_structured, client largeTranscript (new case).
client typecheck passed.

## Left
1. Run: client lint/test; protocol tests; Rust tests of micold-core, daemon structured_history, orchestrator `structured`
   (last runs unconfirmed); fmt check; mise run check.
2. Measure again (scripts in /tmp/m3522 if still there: zz_measure.mjs needs `tail`; mock openTranscript honors it).
3. E2E apps/client/e2e/long-transcript.spec.ts (chromium is installed).
4. Docs: specs/contracts for structured-ws if one lists open_transcript fields.
5. PR with before/after numbers (post on the issue too), report_pr, report_done.
Note for the report: coordinator read_session (directory.rs `read`) still takes only the first daemon part (out of scope).
