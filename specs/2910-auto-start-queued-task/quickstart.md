# Quickstart: auto-start (#2910)

A. Backend: `scripts/build-lock.sh cargo test -p micold-core auto_start`; `mise run check`; schema check `mise run api-types -- --check`.
B. Visual: open a project's board settings, switch auto-start on, set the cap to 2, save, reload: both persist; enter 0 or 101: refused with "1 to 100".
C. Flow: queue two tasks under a running coordinator with a free PLAN slot: both start, the inbox has two `auto_started` notices.
