import type { Api, AuthService, OrchestratorApi } from "../src/api";
import { ApiError, createAuthSession, isAuthFailure } from "../src/api";
import { assertNever, projectId, type ConnectionState, type Snapshot } from "../src/types";

const empty: Snapshot = { seq: 0, daemons: [], projects: [], locations: [], sessions: [] };

function stubApi(): Api {
  const state: ConnectionState = { kind: "connected" };
  const orchestrator: OrchestratorApi = {
    getSnapshot: async () => empty,
    subscribe: () => () => undefined,
    onSnapshot: () => () => undefined,
    readSession: async () => [],
    retry: () => undefined,
    listProviders: async () => [],
    createSession: () => Promise.reject(new ApiError("unavailable")),
    endSession: async () => undefined,
    restartSession: async () => undefined,
    dismissLostToOom: async () => undefined,
    renameSession: async () => undefined,
    openTerminal: () => ({ write: () => undefined, resize: () => undefined, close: () => undefined, onOutput: () => () => undefined }),
    stopTurn: async () => undefined,
    stopSession: async () => undefined,
    editQueued: async () => undefined,
    removeQueued: async () => undefined,
    takeQueued: async () => ({ text: "", images: [] }),
    releaseQueue: async () => undefined,
    sendNow: async () => undefined,
    interruptAndSend: async () => undefined,
    readPermissionInput: async () => "",
    openTranscript: () => ({ close: () => undefined, onEvent: () => () => undefined }),
    sendPrompt: async () => undefined,
    answerPermission: async () => undefined,
    onConfirmations: () => () => undefined,
    answerConfirmation: async () => undefined,
    setPermissionMode: async () => undefined,
    setEffort: async () => undefined,
    setModel: async () => undefined,
    reportView: async () => undefined,
    addProject: async () => undefined,
    addProjectByUrl: async () => projectId("d1:p1"),
    listDaemonDetails: async () => [],
    forgetDaemon: async () => undefined,
    reconnectDaemon: async () => undefined,
    createEnrollmentToken: () => Promise.reject(new ApiError("unavailable")),
    listEnrollmentTokens: async () => [],
    revokeEnrollmentToken: async () => undefined,
    listUsers: async () => [],
    listProvisioners: async () => [],
    listProvisionedDaemons: async () => [],
    addProvisionedDaemon: async () => ({ outcome: "invalid_settings", fields: [] }),
    editProvisionedDaemon: async () => ({ outcome: "invalid_settings", fields: [] }),
    startProvisionedDaemon: async () => undefined,
    stopProvisionedDaemon: async () => ({ outcome: "stopped" }),
    removeProvisionedDaemon: async () => ({ outcome: "removed", leftovers: [] }),
    getStartAttempt: async () => ({ steps: [] }),
    replaceProvisionedDaemon: async () => undefined,
    createInvite: () => Promise.reject(new ApiError("unavailable")),
    setUserRole: async () => undefined,
    removeUser: async () => undefined,
    unlinkIdentity: async () => undefined,
    revokeDaemon: async () => undefined,
    dismissEnvNotice: async () => undefined,
    getDaemonEnvAllowlist: async () => ({ editable: true, names: [] }),
    setDaemonEnvAllowlist: async () => ({ editable: true, names: [] }),
    forgetProject: async () => undefined,
    listBranches: async () => [],
    createWorktree: () => Promise.reject(new ApiError("unavailable")),
    getProjectSetup: async () => null,
    setProjectSetup: async () => null,
    runSetup: async () => undefined,
    stopSetup: async () => undefined,
    openSetup: () => ({ close: () => undefined, onEvent: () => () => undefined }),
    listIssues: async () => ({ issues: [], totalOpen: 0, complete: true }),
    listTickets: async () => ({ tickets: [], totalOpen: 0, complete: true }),
    reviewStatus: async () => ({ rows: new Map(), pullRequests: false, issues: false }),
    listChanges: async () => ({ base: { kind: "head" }, files: [], total: 0, omitted: 0 }),
    fileDiff: async () => ({ kind: "text", hunks: [] }),
    prFileDiff: async () => ({ diff: { kind: "text", hunks: [] }, pr: { number: 1, title: "t", headBranch: "b", state: "open", headCommit: "ab".repeat(20) } }),
    getReview: async () => ({ comments: [], sending: false, marks: [] }),
    editReview: async () => ({ comments: [], sending: false, marks: [] }),
    listPrChanges: async () => ({ files: [], total: 0, omitted: 0 }),
    setReviewed: async () => ({ comments: [], sending: false, marks: [] }),
    sendReview: async () => ({ comments: [], sending: false, marks: [] }),
    getStartup: async () => ({ configured: false, restartNeeded: false }),
    getStartupScript: async () => ({ editable: true }),
    setStartupScript: async () => ({ editable: true }),
    getSettings: async () => ({ pullRequests: false, githubIssues: true, jira: false, worktreeGuard: true, saveTerminalHistory: false, defaultProvider: "claude_code", envIncludeEnabled: true, envIncludeScriptPath: "/home/u/.bashrc", envIncludeTimeoutSecs: 10, defaultPromptTemplate: "" }),
    getPlanUsage: async () => null,
    refreshClaudeState: () => Promise.reject(new ApiError("unavailable")),
    renderPromptTemplate: async () => null,
    updateSettings: () => Promise.reject(new ApiError("unavailable")),
    getJiraToken: async () => false,
    setJiraToken: async () => false,
    getHeldTokens: async () => [],
    listInterruptedTasks: async () => [],
    restartTask: async () => undefined,
    getGithubTokens: async () => ({ enabled: false, saved: false }),
    setGithubTokensEnabled: async () => ({ enabled: false, saved: false }),
    setGithubToken: async () => ({ enabled: false, saved: false }),
    listGithubTokens: async () => [],
    listUpstreamCredentials: async () => [],
    addUpstreamCredential: async () => [],
    replaceUpstreamCredential: async () => [],
    removeUpstreamCredential: async () => [],
    mapProjectUpstreams: async () => [],
    addGithubToken: async () => [],
    replaceGithubToken: async () => [],
    removeGithubToken: async () => ({ kind: "removed", tokens: [] }),
    listProjectRegistry: async () => [],
    updateProject: async () => [],
    deleteProject: async () => [],
    addProjectRepository: async () => [],
    removeProjectRepository: async () => [],
    setProjectHarness: async () => [],
    listProjectWarnings: async () => [],
    listCoordinators: async () => [],
    createCoordinator: async () => ({ id: "c", name: "c", projects: [] }),
    setCoordinatorProjects: async () => ({ outcome: "saved", row: { id: "c", name: "c", projects: [] } }),
    setCoordinatorSetting: async () => ({ outcome: "saved", row: { id: "c", name: "c", projects: [] } }),
    previewApproval: async () => ({ projects: [], tasks: [], no_checks_green: [], needs_confirm: false }),
    setTaskSetting: async () => ({ outcome: "confirmation_outdated", preview: { projects: [], tasks: [], no_checks_green: [], needs_confirm: true } }),
    setCoordinatorChoices: async () => ({ id: "c", name: "c", projects: [] }),
    setCoordinatorAutoFix: async () => ({ id: "c", name: "c", projects: [] }),
    setDefaultModel: async () => ({ coordinator: null, worker: null }),
    startCoordinatorSession: async () => undefined,
    startCoordinator: async () => undefined,
    removeCoordinator: async () => ({ outcome: "removed" }),
    discardWorkerPod: async () => ({ outcome: "discarded" }),
    continueAtLastSize: async () => undefined,
    startWorkerSession: async () => undefined,
    listChildren: async () => [],
    listQueue: async () => [],
    listPrs: async () => [],
    reorderQueueTask: async () => { throw new Error("unused"); },
    getTaskPlan: () => Promise.resolve({ body: "", recordedAt: 0 }),
    getTaskSteps: () => Promise.resolve({ version: "", steps: { standing: null, actions: [] } }),
    getProjectFlow: () => Promise.resolve({ kind: "unreadable", reason: "no_answer", detail: "" }),
    getTokenUse: () => Promise.reject(new ApiError("not_found")),
    markSuggestion: () => Promise.resolve(),
    holdTask: () => Promise.reject(new ApiError("refused", "not_found")),
    setTaskAutoFix: () => Promise.reject(new ApiError("refused", "not_found")),
    getFirstRoom: () => Promise.reject(new ApiError("refused", "not_found")),
    runTaskFirst: () => Promise.reject(new ApiError("refused", "not_found")),
    clearTaskFirst: () => Promise.reject(new ApiError("refused", "not_found")),
    resumeTask: () => Promise.reject(new ApiError("refused", "not_found")),
    removeTaskDependency: () => Promise.reject(new ApiError("refused", "not_found")),
    decideTask: () => Promise.reject(new ApiError("refused", "not_found")),
    sendTaskFeedback: () => Promise.reject(new ApiError("refused", "not_found")),
    withdrawApproval: () => Promise.reject(new ApiError("refused", "not_found")),
    retryMerge: () => Promise.reject(new ApiError("refused", "not_found")),
    cancelQueueTask: async () => { throw new Error("unused"); },
    answerQuestion: async () => { throw new Error("unused"); },
    dismissQuestion: async () => { throw new Error("unused"); },
    answerWorkerProposal: async () => { throw new Error("unused"); },
    workerSettings: async () => { throw new Error("unused"); },
    proposalRoom: async () => { throw new Error("unused"); },
    revertWorkerChange: async () => { throw new Error("unused"); },
    listStateFiles: async () => [],
    readStateFile: async () => { throw new Error("unused"); },
    writeStateFile: async () => { throw new Error("unused"); },
    implementationRules: async () => { throw new Error("unused"); },
    setImplementationRules: async () => { throw new Error("unused"); },
    setProjectJiraToken: async () => false,
    dismissTrackerNotice: async () => undefined,
    getLabelMapping: async () => [],
    setLabelMapping: async (_daemon, entries) => entries,
    connection: { get: () => state, subscribe: () => () => undefined },
    caller: { get: () => "owner", subscribe: () => () => undefined },
  };
  const auth: AuthService = {
    listProviders: async () => [],
    signIn: async () => ({ failure: "cancelled" }),
    currentSession: () => null,
    signOut: async () => undefined,
    onSessionLost: () => () => undefined,
  };
  return { orchestrator, auth };
}

describe("protocol interfaces", () => {
  it("are implementable by a stub", async () => {
    const api = stubApi();
    await expect(api.orchestrator.getSnapshot()).resolves.toEqual(empty);
    expect(isAuthFailure(await api.auth.signIn("github"))).toBe(true);
  });

  it("keeps the access token out of any serialised form", () => {
    const session = createAuthSession("tok-secret", { name: "Ada" });
    expect(session.accessToken).toBe("tok-secret");
    expect("toJSON" in session).toBe(false);
    expect(JSON.stringify(session)).not.toContain("tok-secret");
    expect(Object.keys(session)).not.toContain("accessToken");
    expect(isAuthFailure(session)).toBe(false);
  });

  it("carries an error code", () => {
    const err = new ApiError("timeout");
    expect(err).toBeInstanceOf(Error);
    expect(err.code).toBe("timeout");
  });

  it("assertNever throws on a value the union does not allow", () => {
    expect(() => assertNever({ kind: "bogus" } as never)).toThrow(/unexpected/);
  });
});
