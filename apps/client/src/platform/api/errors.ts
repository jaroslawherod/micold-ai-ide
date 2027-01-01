// The client never shows the server's `message` (ws-protocol.md *Errors*): it maps the typed `code`
// to a catalog key of its own (FR-015). A record over the full code union, so a new code fails the
// type check until it has a translation.
import { ApiError, type ApiErrorCode } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";

const KEYS: Record<ApiErrorCode, MessageId> = {
  malformed: "error.malformed",
  unknown_type: "error.unknownType",
  terminal_not_supported: "error.terminalNotSupported",
  not_found: "error.notFound",
  daemon_unreachable: "error.daemonUnreachable",
  timeout: "error.timeout",
  internal: "error.internal",
  project_busy: "error.projectBusy",
  refused: "error.refused",
  unavailable: "error.unavailable",
  unauthenticated: "error.unauthenticated",
  forbidden: "error.forbidden",
  duplicate_name: "error.duplicateName",
  invalid_name: "error.invalidName",
  invalid_owner: "error.invalidOwner",
  invalid_token: "error.invalidToken",
  env_reserved: "error.envReserved",
  env_name_invalid: "error.envNameInvalid",
  upstream_name_taken: "error.upstreamNameTaken",
  invalid_upstream_name: "error.invalidUpstreamName",
  invalid_upstream_url: "error.invalidUpstreamUrl",
  invalid_upstream_auth: "error.invalidUpstreamAuth",
  invalid_upstream_value: "error.invalidUpstreamValue",
  upstream_unsupported: "error.upstreamUnsupported",
  // Over the session's request limit (#1742 FR-018); the reason is `session_rate`.
  rate_limited: "error.rateLimited",
};

export function errorMessageId(code: ApiErrorCode): MessageId {
  return KEYS[code];
}

// A refusal's `reason` (#2061 contracts/terminal-ws.md): the daemon's `ErrorKind`, snake_case, or one
// of the orchestrator's own. The client shows its own text for it, never the server's `message`.
const REFUSALS: Readonly<Record<string, MessageId>> = {
  area_missing: "refusal.areaMissing",
  file_missing: "refusal.fileMissing",
  invalid_area_path: "refusal.invalidAreaPath",
  daemon_offline: "refusal.daemonOffline",
  daemon_too_old: "refusal.daemonTooOld",
  not_found: "refusal.notFound",
  already_exists: "refusal.alreadyExists",
  invalid_input: "refusal.invalidInput",
  busy: "refusal.busy",
  git_failed: "refusal.gitFailed",
  io_failed: "refusal.ioFailed",
  refused: "refusal.refused",
  internal: "refusal.internal",
  needs_confirmation: "refusal.needsConfirmation",
  session_ended: "refusal.sessionEnded",
  not_authorized: "refusal.notAuthorized",
  no_daemon: "refusal.noDaemon",
  unknown_provider: "refusal.unknownProvider",
  unsupported: "refusal.unsupported",
  github_tokens_moved: "refusal.githubTokensMoved",
  not_renamable: "refusal.notRenamable",
  not_permitted: "refusal.notPermitted",
  not_structured: "refusal.notStructured",
  // Provisioned daemons (#1957).
  already_starting: "refusal.alreadyStarting",
  kind_unavailable: "refusal.kindUnavailable",
  not_mismatched: "refusal.notMismatched",
  has_sessions: "refusal.hasSessions",
  // A refused prompt names why (BUG-2216, crates/micold-orchestrator/src/fleet/directory.rs).
  session_not_running: "refusal.sessionNotRunning",
  session_not_started: "refusal.sessionNotStarted",
  start_blocked: "refusal.startBlocked",
  turn_in_progress: "refusal.turnInProgress",
  blank_prompt: "refusal.blankPrompt",
  app_handled: "refusal.appHandled",
  needs_terminal: "refusal.needsTerminal",
  not_a_terminal: "refusal.notATerminal",
  invalid_effort: "refusal.invalidEffort",
  invalid_model: "refusal.invalidModel",
  // A model at create for a daemon that predates it (#1737).
  daemon_outdated: "refusal.daemonOutdated",
  // Auto on a daemon that predates it (#2206 FR-011).
  daemon_needs_upgrade: "refusal.daemonNeedsUpgrade",
  attachment_refused: "refusal.attachmentRefused",
  pictures_unsupported: "refusal.picturesUnsupported",
  not_a_repository: "refusal.notARepository",
  invalid_path: "refusal.invalidPath",
  invalid_branch: "refusal.invalidBranch",
  // Adding a project by GitHub URL (#2081, contracts/add-project-url-ws.md).
  invalid_url: "refusal.invalidUrl",
  no_clone_root: "refusal.noCloneRoot",
  not_ready: "refusal.notReady",
  // GitHub reads on the daemon (#2061 M4c1, contracts/projects-ws.md).
  github_disabled: "refusal.githubDisabled",
  no_github_remote: "refusal.noGithubRemote",
  gh_missing: "refusal.ghMissing",
  not_signed_in: "refusal.notSignedIn",
  no_access: "refusal.noAccess",
  offline: "refusal.offline",
  rate_limited: "refusal.rateLimited",
  timed_out: "refusal.timedOut",
  github_unavailable: "refusal.githubUnavailable",
  github_failed: "refusal.githubFailed",
  // The orchestrator's own GitHub reads, with the project's token (#2126 M2).
  no_github_token: "refusal.noGithubToken",
  github_token_ambiguous: "refusal.githubTokenAmbiguous",
  token_refused: "refusal.tokenRefused",
  // Settings saves (#2061 M5c2, contracts/settings-ws.md).
  invalid_token: "refusal.invalidToken",
  invalid_mapping: "refusal.invalidMapping",
  // A default prompt template that does not parse (feature 1161 FR-005, contracts/settings-ws.md).
  unknown_placeholder: "refusal.unknownPlaceholder",
  unbalanced_brace: "refusal.unbalancedBrace",
  // A project's default prompt over its limit (#2277 FR-018).
  too_long: "refusal.promptTooLong",
  // The start script (#2061 M6a3b, contracts/settings-ws.md).
  not_editable: "refusal.notEditable",
  invalid_startup: "refusal.invalidStartup",
  env_file_set: "refusal.envFileSet",
  config_invalid: "refusal.configInvalid",
  // Reviewed marks and pull request files (#2061 M5e3, M5e5, contracts/review-ws.md).
  not_changed: "refusal.notChanged",
  not_listed: "refusal.notListed",
  pr_too_large: "refusal.prTooLarge",
  // A pull request's file diff and send (#2061 M5e6b).
  pr_not_found: "refusal.prNotFound",
  not_in_pr: "refusal.notInPr",
  pr_moved: "refusal.prMoved",
  diff_too_large: "refusal.diffTooLarge",
  // Daemon connections (#2061 M5g3a).
  daemon_online: "refusal.daemonOnline",
  // Enrollment tokens (#1729 FR-019, contracts/client-api.md).
  not_pending: "refusal.notPending",
  ttl_out_of_range: "refusal.ttlOutOfRange",
  invalid_label: "refusal.invalidLabel",
  invalid_daemon_id: "refusal.invalidDaemonId",
  daemon_enrolled: "refusal.daemonEnrolled",
  enroll_not_configured: "refusal.enrollNotConfigured",
  // The owner's users screen (#1953 FR-005, FR-014).
  last_owner: "refusal.lastOwner",
  unknown_user: "refusal.unknownUser",
  // A project's Issue tracker setting refuses the read (#2341 FR-011).
  tracker_none: "refusal.tracker.trackerNone",
  tracker_other: "refusal.tracker.trackerOther",
  no_github_repository: "refusal.tracker.noGithubRepository",
  github_repository_forbidden: "refusal.tracker.githubRepositoryForbidden",
  // A worker that waits for room, told to go on at its last size (#3079).
  not_waiting_for_room: "refusal.worker.notWaitingForRoom",
  has_room: "refusal.worker.hasRoom",
  last_size_unknown: "refusal.worker.lastSizeUnknown",
  cluster_unavailable: "refusal.worker.clusterUnavailable",
  not_stored: "coordinator.worker.lastSize.notStored",
  // Coordinators (#2451, #2778 FR-002) and a project's repositories (#2778 FR-083).
  duplicate_name: "refusal.coordinator.duplicateName",
  owner_only: "refusal.coordinator.ownerOnly",
  reserved_name: "refusal.coordinator.reservedName",
  invalid_name: "refusal.coordinator.invalidName",
  invalid_project: "refusal.coordinator.invalidProject",
  too_many_projects: "refusal.coordinator.tooManyProjects",
  invalid_choice: "refusal.coordinator.invalidChoice",
  // A question's answer (#2778 M3, FR-033, FR-036).
  already_answered: "refusal.question.alreadyAnswered",
  question_closed: "refusal.question.closed",
  invalid_answer: "refusal.question.invalidAnswer",
  use_the_proposal: "refusal.question.useTheProposal",
  too_large: "refusal.question.tooLarge",
  no_capacity: "refusal.coordinator.noCapacity",
  // Workers in pods of their own (#2915 FR-019, FR-020, FR-028).
  worker_daemon: "refusal.coordinator.workerDaemon",
  not_kept: "refusal.coordinator.notKept",
  unsaved_work: "refusal.coordinator.unsavedWork",
  unknown_project: "refusal.coordinator.unknownProject",
  invalid_repository_url: "refusal.repository.invalidUrl",
  duplicate_repository: "refusal.repository.duplicate",
  repository_in_use: "refusal.repository.inUse",
  unknown_repository: "refusal.repository.unknown",
  last_repository: "refusal.repository.last",
  harness_repository: "refusal.repository.harness",
  // A project's own limits and rules of its board (#2814 FR-012).
  invalid_kanban: "refusal.invalidKanban",
  // The user's reorder and cancel of a task in TODO (#2778 M5, FR-065).
  task_running: "refusal.queue.taskRunning",
  task_finished: "refusal.queue.taskFinished",
  not_blocked: "refusal.queue.notBlocked",
  // A session's waiting messages and a cut permission request (#3001).
  coordinator_session: "refusal.coordinatorSession",
  queue_gone: "queue.gone",
  queue_pictures_changed: "refusal.queue.picturesChanged",
  queue_edit_outdated: "refusal.queue.editOutdated",
  // Send now (#3218).
  needs_turn_end: "refusal.queue.needsTurnEnd",
  session_held: "refusal.queue.sessionHeld",
  send_now_outdated: "refusal.queue.sendNowOutdated",
  turn_ended: "refusal.queue.turnEnded",
  prompt_closed: "permission.closed",
  // Tasks on hold and first tasks (#2956).
  on_hold: "refusal.hold.onHold",
  waits_for_room: "refusal.hold.waitsForRoom",
  held_dependency: "refusal.hold.dependency",
  // A decision about an item in REVIEW/SHIP (#2814 FR-041).
  not_in_review: "refusal.decision.notInReview",
  waits_for_go_ahead: "refusal.decision.waitsForGoAhead",
  heads_changed: "refusal.decision.headsChanged",
  already_decided: "refusal.decision.alreadyDecided",
  note_required: "refusal.decision.noteRequired",
  not_approved: "refusal.decision.notApproved",
  // Feedback on a task's changes (#3178).
  no_worker: "review.task.noWorker",
  already_merged: "refusal.decision.alreadyMerged",
  merge_under_way: "refusal.decision.mergeUnderWay",
  merges_without_approval: "refusal.decision.mergesWithoutApproval",
};

export const REFUSAL_REASONS: readonly string[] = Object.keys(REFUSALS);

/** The catalog key for a refusal reason; an unknown one gets the generic refusal. */
export function refusalMessage(reason: string): MessageId {
  return Object.hasOwn(REFUSALS, reason) ? REFUSALS[reason]! : "refusal.unknown";
}

/** The catalog key for a stream's refusal: its daemon reason when it has one, else its error code. */
export function streamRefusalMessage(code: ApiErrorCode, reason?: string): MessageId {
  if (reason !== undefined) return refusalMessage(reason);
  // The wire is not validated: a code this client does not know gets the generic refusal.
  return Object.hasOwn(KEYS, code) ? KEYS[code] : "refusal.unknown";
}

// A Jira read's refusal (#2061 M4c3, contracts/projects-ws.md): some reasons share GitHub's names,
// so a Jira read is worded from its own table.
const JIRA_REFUSALS: Readonly<Record<string, MessageId>> = {
  jira_disabled: "refusal.jira.disabled",
  not_connected: "refusal.jira.notConnected",
  no_token: "refusal.jira.noToken",
  credentials_refused: "refusal.jira.credentialsRefused",
  no_access: "refusal.jira.noAccess",
  offline: "refusal.jira.offline",
  rate_limited: "refusal.jira.rateLimited",
  timed_out: "refusal.jira.timedOut",
  not_jira_cloud: "refusal.jira.notJiraCloud",
  jira_failed: "refusal.jira.failed",
};

export const JIRA_REFUSAL_REASONS: readonly string[] = Object.keys(JIRA_REFUSALS);

/** Like `errorKeyOf`, for a Jira read: its refusals in Jira's words. */
export function jiraErrorKeyOf(err: unknown): MessageId {
  if (err instanceof ApiError && err.code === "refused" && err.reason !== undefined && Object.hasOwn(JIRA_REFUSALS, err.reason)) return JIRA_REFUSALS[err.reason]!;
  return errorKeyOf(err);
}

/** The catalog key for whatever a request threw; anything that is not an `ApiError` is `unavailable`. */
export function errorKeyOf(err: unknown): MessageId {
  if (!(err instanceof ApiError)) return errorMessageId("unavailable");
  if (err.code === "refused" && err.reason !== undefined) return refusalMessage(err.reason);
  return errorMessageId(err.code);
}
