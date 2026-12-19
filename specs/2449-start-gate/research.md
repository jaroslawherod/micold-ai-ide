# Research: Start gate and cap (2449)

## R1. Where the decision lives
- **Decision**: a pure function in `micold-core` (`start_gate::decide`) on readings, settings and role; the daemon only gathers readings.
- **Why**: testable as a table with no processes; one formula shared with `memory::cap`.
- **Rejected**: gating inside the daemon's tool code (not unit-testable); keeping the shell script as the source (cannot see the pod's live sessions, drifts from the runtime).

## R2. Coordinator weight
- **Decision**: a coordinator weighs one third of a worker and is added on top of the worker cap (capacity `3 * cap + 1` thirds).
- **Rejected**: counting it as a full worker (a 6 GiB daemon would hold only 2 workers beside it); excluding it entirely (the skill's old "this session not counted" gives no limit on a second coordinator).

## R3. Default mode
- **Decision**: `block`, for tool-created sessions only. Amended by owner decision D7: the default is `warn` until M5 of #2286.
- **Why**: the script gate failed closed; a `warn` default would drop the cap the day the script goes.
- **Rejected**: `warn` default (first draft); gating sessions a person starts in the app (Principle II).

## R4. Unreadable figures
- **Decision**: skip the check (no cgroup limit means no cap and no memory check; no load average means no load check).
- **Rejected**: fail closed, which the script did only because it had no other source.

## R5. How callers get the verdict after the script goes
- **Decision**: a read-only tool `start_capacity`; the agent passes the verdict to `queue.sh pop --gate`.
- **Why**: a script has no supported way to hold the session binding and bearer for the tool server.
- **Rejected**: keep `supervisor.sh gate` as a wrapper (violates issue criterion 2 and keeps two formulas); give scripts the bearer (widens secret exposure).

## R6. One decision for refusal and view
- **Decision**: `capacity(readings, gate, role)` computes everything and `decide` is `capacity(..).verdict`; the tool passes `Role::Worker`, so the tool and a refusal agree by construction.
- **Rejected**: a second code path for the tool (can drift; SC-002 requires agreement).

## R7. Role of the project-root coordinator
- **Decision**: keep as a follow-up (nothing stores `Role::Coordinator` yet); until then the coordinator holds one worker slot.
- **Rejected**: storing the role in this change (a session-model change outside M4).
