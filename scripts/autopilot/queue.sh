#!/usr/bin/env bash
# The coordinator's task queue (#2591): the queue is changed only through these commands, on the
# `bot-ledger` YAML `.orchestrator/<bot>.yml` (`units[].state: queued`, `queue: N`).
#   queue.sh add <bot> <issue> [--flow F] [--goal TEXT] [--model M] [--blocked-by N,M] [--project P]
#   queue.sh push <bot> <issue>        a queued unit to the front
#   queue.sh move <bot> <issue> <pos>  a queued unit to position <pos> (1 = front)
#   queue.sh drop <bot> <issue>        remove a queued row
#   queue.sh list <bot>                the queue in order: pos, issue, flow, goal, blocked-by
#   queue.sh next <bot>                what to start now: first row whose blocked-by issues are closed
#   queue.sh pop <bot> --gate PASS|FAIL "<reason>"
#                                      print `next` and mark it `starting`. The capacity verdict is the caller's: read
#                                      the daemon's `start_capacity` tool and pass `admit` as PASS, or FAIL with its
#                                      `reason`. FAIL refuses with that reason; at the bot's own cap (`running < cap`)
#                                      pop refuses too; a missing or malformed --gate is exit 2 and changes nothing.
#   queue.sh resume-check <bot> <unit>
#                                      before a resume (start_session of an existing unit): pass (`ok`) when the ledger's live rows
#                                      (starting, running, asking) except <unit>'s own are below the cap; else exit 1 with
#                                      `refused: cap-breach: N running, cap C`, also a `failure` event in the ledger. No supervisor.sh call.
# <bot> is a bot name (file .orchestrator/<bot>.yml under $ORCHESTRATOR_DIR, default `.orchestrator`) or a path.
# Every write validates `bot-ledger`, takes a lock and replaces the file atomically. Exit 1: refused; exit 2: usage.
exec python3 -B "$(dirname "$0")/queue.py" "$@"
