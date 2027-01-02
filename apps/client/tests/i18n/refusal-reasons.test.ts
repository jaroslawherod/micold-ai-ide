// #2061 T022: every daemon refusal reason has a translation in every shipped locale.
import { ApiError } from "@micold/protocol";
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";
import { errorKeyOf, jiraErrorKeyOf, JIRA_REFUSAL_REASONS, REFUSAL_REASONS, refusalMessage } from "../../src/platform/api/errors";

// The daemon's `ErrorKind`, snake_case (crates/micold-core/src/platform/protocol/messages.rs), plus the
// orchestrator's own reasons (contracts/terminal-ws.md).
const REASONS = [
  // A coordinator's state area (#3160).
  "area_missing", "file_missing", "invalid_area_path", "daemon_offline", "daemon_too_old",
  // A worker told to go on at its last size (#3079).
  "not_waiting_for_room", "has_room", "last_size_unknown", "cluster_unavailable", "not_stored",
  // Workers in pods of their own (#2915).
  "worker_daemon",
  "not_kept",
  "unsaved_work",
  "not_found",
  // #2126 M6 (FR-013): a per-daemon GitHub token request for a daemon that takes work orders.
  "github_tokens_moved",
  "already_exists",
  "invalid_input",
  "busy",
  "git_failed",
  "io_failed",
  "refused",
  "internal",
  "needs_confirmation",
  "session_ended",
  "not_authorized",
  "no_daemon",
  // What the orchestrator itself sends (crates/micold-orchestrator/src/fleet/directory.rs).
  "unknown_provider",
  "unsupported",
  "not_renamable",
  "not_permitted",
  "not_structured",
  // A refused prompt (BUG-2216).
  "session_not_running",
  "session_not_started",
  "start_blocked",
  "turn_in_progress",
  "blank_prompt",
  "app_handled",
  // A waiting message and a cut permission request (#3001).
  "queue_gone",
  "coordinator_session",
  "queue_pictures_changed",
  "queue_edit_outdated",
  // Send now (#3218).
  "needs_turn_end",
  "session_held",
  "send_now_outdated",
  "turn_ended",
  "prompt_closed",
  "needs_terminal",
  "not_a_terminal",
  "invalid_effort",
  // Pictures to an agent that takes none (#3520).
  "pictures_unsupported",
  // Model chip (#2344, FR-004).
  "invalid_model",
  "daemon_needs_upgrade",
  "daemon_outdated",
  "attachment_refused",
  // Projects and worktrees (#2061 M4b, contracts/projects-ws.md).
  "not_a_repository",
  "invalid_path",
  "invalid_branch",
  // Adding a project by GitHub URL (#2081).
  "invalid_url",
  "no_clone_root",
  "not_ready",
  // GitHub reads (#2061 M4c1, crates/micold-daemon/src/trackers/github_reads.rs).
  "github_disabled",
  "no_github_remote",
  "gh_missing",
  "not_signed_in",
  "no_access",
  "offline",
  "rate_limited",
  "timed_out",
  "github_unavailable",
  "github_failed",
  // The orchestrator's own GitHub reads (#2126 M2, orchestrator/github_api.rs).
  "no_github_token",
  "github_token_ambiguous",
  "token_refused",
  "invalid_token",
  "invalid_mapping",
  // A default prompt template that does not parse (1161 FR-005).
  "unknown_placeholder",
  "unbalanced_brace",
  // A project's default prompt over its limit (#2277 FR-018).
  "too_long",
  // The start script (#2061 M6a3b).
  "not_editable",
  "invalid_startup",
  "env_file_set",
  "config_invalid",
  // Reviewed marks and pull request files (#2061 M5e3, M5e5).
  "not_changed",
  "not_listed",
  "pr_too_large",
  // A pull request's file diff and send (#2061 M5e6b).
  "pr_not_found",
  "not_in_pr",
  "pr_moved",
  "diff_too_large",
  "daemon_online",
  // Enrollment tokens (#1729 FR-019, crates/micold-orchestrator/src/access/enroll_api.rs).
  "not_pending",
  "ttl_out_of_range",
  "invalid_label",
  "invalid_daemon_id",
  "daemon_enrolled",
  "enroll_not_configured",
  "last_owner",
  "unknown_user",
  // A project's Issue tracker setting refuses the read (#2341 FR-011).
  "tracker_none",
  "tracker_other",
  "no_github_repository",
  "github_repository_forbidden",
  // Provisioned daemons (#1957).
  "already_starting",
  "kind_unavailable",
  "not_mismatched",
  "has_sessions",
  // Coordinators (#2451, #2778) and a project's repositories (#2778 FR-083).
  "duplicate_name",
  "reserved_name",
  "invalid_name",
  "invalid_project",
  "too_many_projects",
  "already_answered",
  "question_closed",
  "invalid_answer",
  "use_the_proposal",
  "invalid_choice",
  "too_large",
  "no_capacity",
  "unknown_project",
  "invalid_repository_url",
  "duplicate_repository",
  "repository_in_use",
  "unknown_repository",
  "last_repository",
  "harness_repository",
  // A project's own limits and rules of its board (#2814).
  "invalid_kanban",
  // The user's reorder and cancel of a task in TODO (#2778 M5).
  "task_running",
  "task_finished",
  "not_blocked",
  "on_hold",
  "owner_only",
  "waits_for_room",
  "held_dependency",
  "not_in_review",
  "heads_changed",
  "already_decided",
  "note_required",
  "not_approved",
  // #3158: withdrawing an approval.
  "already_merged",
  "merge_under_way",
  "merges_without_approval",
  "waits_for_go_ahead",
  // Feedback on a task's changes (#3178).
  "no_worker",
];

describe("refusal reasons", () => {
  it.each(REASONS)("%s has a key with text in en and pl", (reason) => {
    const key = refusalMessage(reason);
    expect(key).not.toBe(refusalMessage("no_such_reason_ever"));
    expect((en as Record<string, string>)[key]).toBeTruthy();
    expect((pl as Record<string, string>)[key]).toBeTruthy();
  });

  it("lists exactly the known reasons", () => {
    expect([...REFUSAL_REASONS].sort()).toEqual([...REASONS].sort());
  });

  it("falls back to a translated generic refusal for an unknown reason", () => {
    const key = refusalMessage("brand_new_reason");
    expect((en as Record<string, string>)[key]).toBeTruthy();
    expect((pl as Record<string, string>)[key]).toBeTruthy();
  });

  it("maps a refused ApiError by its reason", () => {
    expect(errorKeyOf(new ApiError("refused", "session_ended"))).toBe(refusalMessage("session_ended"));
    expect(errorKeyOf(new ApiError("refused"))).toBe("error.refused");
  });
});

// Jira reads (#2061 M4c3, crates/micold-daemon/src/trackers/jira_reads.rs): worded for Jira, not GitHub.
describe("Jira refusal reasons", () => {
  const JIRA = ["jira_disabled", "not_connected", "no_token", "credentials_refused", "no_access", "offline", "rate_limited", "timed_out", "not_jira_cloud", "jira_failed"];
  it("lists exactly the ten Jira reasons", () => {
    expect([...JIRA_REFUSAL_REASONS].sort()).toEqual([...JIRA].sort());
  });
  it.each(JIRA)("translates %s in every locale, never with GitHub's wording", (reason) => {
    const key = jiraErrorKeyOf(new ApiError("refused", reason));
    expect(key.startsWith("refusal.jira.")).toBe(true);
    expect((en as Record<string, string>)[key]).toBeTruthy();
    expect((pl as Record<string, string>)[key]).toBeTruthy();
    expect((en as Record<string, string>)[key]).not.toMatch(/GitHub/);
  });
  it("falls back to the general mapping for anything else", () => {
    expect(jiraErrorKeyOf(new ApiError("refused", "not_found"))).toBe(refusalMessage("not_found"));
    expect(jiraErrorKeyOf(new Error("x"))).toBe(errorKeyOf(new Error("x")));
  });
});
