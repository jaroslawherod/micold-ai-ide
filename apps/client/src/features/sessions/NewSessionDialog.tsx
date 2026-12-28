// Starting a session (#2061 FR-001, US1 scenario 1) in two steps (2310): the Picker, a worktree on an
// online daemon, then the Details, an agent (one of the providers that daemon offers, or Terminal) and
// the rest. Given a `locationId` the dialog is for that worktree and opens on Details (FR-003); without
// one it opens on the Picker (FR-004), on the selected worktree, else the open session's (2174 FR-010),
// and the daemon's default kind. A refusal is shown translated and the form stays open; with no daemon
// online, or no project on one, the dialog says so and cannot start (#3074). A structured session also offers
// its permission mode, Auto pre-selected and always sent; Bypass asks first (#2206 FR-012). This component owns the state
// and the request, so Change and Next lose nothing; the two steps only draw it.
import React, { useEffect, useMemo, useState } from "react";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import type { Daemon, DaemonId, LocationId, NewSessionKind, PermissionMode, Project, ProjectId, SessionId } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { BypassConfirmDialog } from "./BypassConfirmDialog";
import { DEFAULT_PERMISSION_MODE, modeChoice } from "./permissionModes";
import { NewSessionDetails, TERMINAL } from "./NewSessionDetails";
import { ModelNameDialog } from "./ModelNameDialog";
import { DEFAULT_MODEL, newSessionModels, OTHER_MODEL } from "./newSessionModels";
import { NewSessionPicker } from "./NewSessionPicker";
import { newWorktreeProject, preselection, worktreeChoices } from "./worktreeChoices";
import { useT } from "../../i18n/IntlProvider";
import { useRequest } from "../../platform/api/useRequest";
import { onlineDaemons, useNoDaemon } from "../fleet/noDaemon";
import { NoDaemonNotice } from "../fleet/NoDaemonNotice";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
/** Providers whose CLI the daemon can run as a structured session (micold-core `structured_args`). */
const STRUCTURED_PROVIDERS: ReadonlySet<string> = new Set(["claude_code"]);
const NO_DAEMONS: readonly Daemon[] = [];

/** Where a new worktree's first prompt is rendered: its daemon and project, and the title of the issue or ticket it was made from (#2061 M6c3). */
export interface FirstPromptSource {
  daemon: DaemonId;
  project: ProjectId;
  issueTitle?: string;
  /** The plain-text body of that issue, for `{issue_body}` (#2198). */
  issueBody?: string;
}

export interface NewSessionDialogProps {
  visible: boolean;
  /** The location the dialog is for (a worktree just created, or the row's): opens on Details, and waits for it until the feed has it. */
  locationId?: LocationId;
  /** The location to check by default when its daemon is online (the selected worktree); else the open session's, else the first. */
  preferredLocationId?: LocationId;
  /** The session open in view: its worktree is preselected when no location is given. */
  openSession?: SessionId;
  /** Set for the worktree just created at `locationId`: an agent session there is offered a first prompt, prefilled from the daemon's default prompt template. */
  firstPrompt?: FirstPromptSource;
  /** Absent: the Picker has no "+ New worktree…" link. Else it closes nothing itself: the host opens the new-worktree flow for `project`. */
  onNewWorktree?: (project: Project) => void;
  onDismiss(): void;
  onCreated(id: SessionId): void;
}

export function NewSessionDialog({ visible, locationId, preferredLocationId, openSession, firstPrompt, onNewWorktree, onDismiss, onCreated }: NewSessionDialogProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const everyChoice = useMemo(() => (snapshot ? worktreeChoices(snapshot, connection) : []), [snapshot, connection]);
  // The worktrees on a live daemon: where a session can go now.
  const choices = useMemo(() => everyChoice.filter((c) => c.live), [everyChoice]);
  const [step, setStep] = useState<"picker" | "details">(locationId ? "details" : "picker");
  const [picked, setPicked] = useState<LocationId | undefined>(locationId);
  // The selected worktree, else the open session's, else the first usable one, among those online, is
  // checked by default and then pinned like a pick: a checked location never moves to another one on its
  // own (its daemon went offline, or a new worktree is not in the feed yet).
  const openLocation = snapshot?.sessions.find((s) => s.id === openSession)?.locationId;
  const firstChoice = preselection(everyChoice, preferredLocationId, openLocation);
  useEffect(() => {
    if (picked === undefined && firstChoice !== undefined) setPicked(firstChoice);
  }, [picked, firstChoice]);
  const pending = picked !== undefined && picked === locationId && !snapshot?.locations.some((l) => l.id === picked);
  const choice = choices.find((c) => c.location.id === (picked ?? firstChoice));
  const daemon = choice?.daemonId;
  const daemonName = snapshot?.daemons.find((d) => d.id === daemon)?.name ?? daemon ?? "";
  // Why there is nothing to start in, if so.
  const noDaemon = useNoDaemon();
  const noPlace = connection.kind !== "connected" ? "session.new.disconnected" : snapshot && onlineDaemons(snapshot).length > 0 ? "session.new.noProject" : "noDaemon.waiting.title";
  const pickerMessage = pending ? t("session.new.waitingLocation") : choices.length > 0 ? undefined : noDaemon ? <NoDaemonNotice t={t} state={noDaemon} /> : t(noPlace);
  const message = pickerMessage ?? (!choice ? t("session.new.locationGone") : undefined);
  const newWorktree = onNewWorktree && newWorktreeProject(choices, choice?.location.id, [preferredLocationId, openLocation]);
  const [providers, setProviders] = useState<string[]>([]);
  // The user's pick of kind wins; until then the daemon's default, when it offers it, else Terminal.
  const [pickedKind, setKind] = useState<string | undefined>(undefined);
  const [defaultKind, setDefaultKind] = useState<string | undefined>(undefined);
  // Start waits for the daemon's providers and settings, so it never starts Terminal in their place (FR-010).
  const [kindKnown, setKindKnown] = useState(false);
  const kind = pickedKind ?? (defaultKind && providers.includes(defaultKind) ? defaultKind : TERMINAL);
  // A provider that can run structured always does: the daemon starts it structured when the request
  // names no `structured` (#2225 FR-001, FR-006), so the dialog has no checkbox and sends none.
  const offersStructured = STRUCTURED_PROVIDERS.has(kind);
  // The mode of a structured session: Auto until the user picks another, never Bypass unasked (FR-010).
  const [mode, setMode] = useState<PermissionMode>(DEFAULT_PERMISSION_MODE);
  const [confirmingBypass, setConfirmingBypass] = useState(false);
  const offersMode = offersStructured;
  // The model of a structured Claude Code session: Default until the user picks one, or types a name (#1737).
  const [model, setModel] = useState<string>(DEFAULT_MODEL);
  const [typingModel, setTypingModel] = useState(false);
  const { busy, failure, run, clear } = useRequest();
  // The first prompt: the template rendered for `locationId` until the user types in the field, then theirs
  // (1161 FR-007). The template is shown only while that worktree is the pick, so a render that lands
  // after another pick never reaches it, and picking the worktree again brings it back (2310 FR-014).
  const [template, setTemplate] = useState("");
  const [typed, setTyped] = useState<string | undefined>(undefined);
  const prompt = typed ?? (picked === locationId ? template : "");
  const { daemon: promptDaemon, project: promptProject, issueTitle, issueBody } = firstPrompt ?? {};
  // Any agent takes one: a plain terminal runs a shell (2310 FR-014).
  const offersPrompt = kind !== TERMINAL;

  useEffect(() => {
    if (!visible || !promptDaemon || !promptProject || !locationId) return;
    let current = true;
    // No template, or a failed render, leaves the field empty: it never stops the start (1161 FR-012).
    orchestrator.renderPromptTemplate(promptDaemon, promptProject, locationId, issueTitle, issueBody).then(
      (text) => current && setTemplate(text ?? ""),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator, visible, promptDaemon, promptProject, locationId, issueTitle, issueBody]);

  useEffect(() => {
    // Another daemon offers other providers: forget the old list and choice until it answers.
    setProviders([]);
    setKind(undefined);
    setDefaultKind(undefined);
    setMode(DEFAULT_PERMISSION_MODE);
    setModel(DEFAULT_MODEL);
    setConfirmingBypass(false);
    setKindKnown(false);
    if (!visible || !daemon) return;
    let current = true;
    const listed = orchestrator.listProviders(daemon).then(
      (rows) => current && setProviders(rows),
      () => current && setProviders([]),
    );
    // No answer, or no default, leaves Terminal (FR-010).
    const set = orchestrator.getSettings(daemon).then(
      (settings) => current && setDefaultKind(settings.defaultProvider || undefined),
      () => undefined,
    );
    void Promise.all([listed, set]).then(() => current && setKindKnown(true));
    return () => {
      current = false;
    };
  }, [orchestrator, daemon, visible]);

  // Closing while a start runs would drop the new session unopened.
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const start = () => {
    if (!choice?.usable) return;
    const chosen: NewSessionKind = kind === TERMINAL ? "terminal" : { provider: kind };
    const where = { daemon: choice.daemonId, project: choice.project.id, location: choice.location.id };
    // Exactly what the field holds; a blank one is no prompt (1161 FR-006, FR-007).
    const options = { ...(offersMode ? { permissionMode: mode } : {}), ...(offersStructured && model !== DEFAULT_MODEL ? { model } : {}), ...(offersPrompt && prompt.trim() ? { prompt } : {}) };
    run(() => (Object.keys(options).length ? orchestrator.createSession(where, chosen, options) : orchestrator.createSession(where, chosen)), onCreated);
  };

  // An unusable worktree is listed but cannot be gone to (FR-007, FR-008).
  const canNext = choice?.usable === true;
  const next = () => {
    if (canNext) setStep("details");
  };
  const change = () => {
    clear();
    setStep("picker");
  };
  return (
    <>
      <AppDialog
        visible={visible}
        onDismiss={dismiss}
        busy={busy}
        title={t("session.new.title")}
        testID="new-session-dialog"
        actions={
          <>
            <AppButton testID="new-session-cancel" label={t("common.cancel")} onPress={dismiss} disabled={busy} />
            {step === "picker" ? (
              <AppButton testID="new-session-next" label={t("session.new.next")} emphasis="primary" onPress={next} disabled={!canNext} />
            ) : (
              <AppButton testID="new-session-start" label={t("session.new.start")} emphasis="primary" onPress={start} disabled={!choice?.usable || !kindKnown || busy} />
            )}
          </>
        }
      >
        {step === "picker" ? (
          <NewSessionPicker
            t={t}
            choices={everyChoice}
            daemons={snapshot?.daemons ?? NO_DAEMONS}
            picked={picked ?? firstChoice}
            preferred={preferredLocationId}
            open={openLocation}
            message={pickerMessage}
            onPick={setPicked}
            onSubmit={next}
            onNewWorktree={onNewWorktree && newWorktree ? () => onNewWorktree(newWorktree) : undefined}
            newWorktreeProject={newWorktree?.name}
          />
        ) : (
          <NewSessionDetails
            t={t}
            choice={choice}
            daemonName={daemonName}
            message={message}
            canChange={choices.length > 0 && !pending}
            providers={providers}
            kind={kind}
            mode={mode}
            offersMode={offersMode}
            models={offersStructured ? newSessionModels(kind, model, t) : undefined}
            model={model}
            offersPrompt={offersPrompt}
            prompt={prompt}
            busy={busy}
            failure={failure ? t(failure) : undefined}
            onChange={change}
            onKind={setKind}
            onModel={(next) => (next === OTHER_MODEL ? setTypingModel(true) : setModel(next))}
            onMode={(next) => (modeChoice(next).bypass ? next !== mode && setConfirmingBypass(true) : setMode(next))}
            onPrompt={setTyped}
          />
        )}
      </AppDialog>
      {typingModel ? (
        <ModelNameDialog
          onConfirm={(name) => {
            setModel(name);
            setTypingModel(false);
          }}
          onDismiss={() => setTypingModel(false)}
        />
      ) : null}
      {confirmingBypass ? (
        <BypassConfirmDialog
          onConfirm={() => {
            setMode("bypass");
            setConfirmingBypass(false);
          }}
          onCancel={() => setConfirmingBypass(false)}
        />
      ) : null}
    </>
  );
}
