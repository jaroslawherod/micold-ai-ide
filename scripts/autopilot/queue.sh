#!/usr/bin/env bash
# The orchestrator bot's task queue (#2591): the queue is changed only through these commands, on the
# `bot-ledger` YAML `.orchestrator/<bot>.yml` (`units[].state: queued`, `queue: N`).
#   queue.sh add <bot> <issue> [--flow F] [--goal TEXT] [--model M] [--blocked-by N,M] [--project P]
#   queue.sh push <bot> <issue>        a queued unit to the front
#   queue.sh move <bot> <issue> <pos>  a queued unit to position <pos> (1 = front)
#   queue.sh drop <bot> <issue>        remove a queued row
#   queue.sh list <bot>                the queue in order: pos, issue, flow, goal, blocked-by
#   queue.sh next <bot>                what to start now: first row whose blocked-by issues are closed
#   queue.sh pop <bot>                 print `next` and mark it `starting`, if `supervisor.sh gate` passes
# <bot> is a bot name (file .orchestrator/<bot>.yml under $ORCHESTRATOR_DIR, default `.orchestrator`) or a path.
# Every write validates `bot-ledger`, takes a lock and replaces the file atomically. Exit 1: refused.
exec python3 -B "$(dirname "$0")/queue.py" "$@"
