# Contract: startup resume sweep

Runs once at daemon startup, after `present_interrupted_resumable_at_startup` and before the accept
loop returns control for new work, unless `auto_resume_on_restart = false`.

1. Read `memory-last.json` and the current `oom_kill`; set `lost_to_oom` on sessions with
   `was_running` when it rose (research D10).
2. Take every session with `was_running`, not user-stopped, with a resumable conversation
   (`Session::resume_handle`); sessions without one are shown lost, not started.
3. `plan_resume` (exactly `max` launches, the next restart gives up): sessions with `resume_attempts >= max` go to `give_up` (settle `Failed`,
   reason in research D7). If the restart followed an `oom_kill`, admit sessions one at a time
   while `available >= threshold` and live units < `cap`; the rest are `wait`. Without an `oom_kill`
   all are `start_now` (the gate guards overload, not a normal restart).
4. For each `start_now`: increment `resume_attempts` and write it **synchronously and durably**
   (write-rename plus fsync, outside the state lock, bypassing the asynchronous record writer of
   `session_records.rs`) before calling `start_session_gated` (idempotent). Local and stateless
   modes alike: a daemon that dies right after launch must find the increment on disk. The
   `auto_resume` loop test SIGKILLs the daemon right after the launch, never a clean shutdown. For each `wait`: lifecycle `WaitingForMemory`; a task re-plans on every sampler tick
   until empty.
5. `resume_attempts` resets per research D7 (recovered, clean exit, user action).

No cgroup files: step 1 is skipped, step 3 admits all; resume still runs (FR-010).
SC-003: all sessions running or queued within 60 s of startup.
