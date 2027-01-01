// A terminal session's live terminal (#2061 US1 scenarios 2-4): xterm with fit, unicode11 and web
// links, 10 000 lines of scrollback. On open it replays the retained output, then continues live; after a lost
// connection it resumes from the next unseen position (stream.ts). The terminal itself lives in the registry
// (terminalRegistry.ts), not in this view: leaving a session detaches it and returning moves it back, so
// its screen and scrollback survive a switch and the stream reopens from where it left off (#2198 FR-005). Input goes out only while live. It
// sits in a framed surface whose placeholder says it is connecting, open with no output yet, or why it
// was refused, until the first output (2174 FR-029); its Paste action is in the session header (paste.tsx).
import "@xterm/xterm/css/xterm.css";
import React, { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal } from "@xterm/xterm";
import type { TerminalHandle, TerminalPosition } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT, useTranslator } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { openLink } from "../../../platform/openLink";
import { spacing } from "../../../theme/tokens.generated";
import { isSessionStepKey } from "../../../platform/shortcuts";
import { refusalMessage } from "../../../platform/api/errors";
import { loadTerminalFont, terminalFontStack, terminalLoadingFamily } from "../../../platform/fonts";
import { AppText } from "../../../ui/AppText";
import { registerPaste } from "./paste";
import { noPending, onEvent, queueInput, reopen, settleInput, takeSerial, type PendingInput, type StreamAction, type StreamState } from "./stream";
import { acquireTerminal, peekTerminal, type TerminalScreen } from "./terminalRegistry";
import type { TerminalViewProps } from "./TerminalView";

export type { TerminalViewProps } from "./TerminalView";

export const SCROLLBACK_LINES = 10_000;

/** Pasted text as the session takes it (US1 scenario 5): line ends as Enter, bracketed under mode 2004. */
export function pasteBytes(text: string, bracketed: boolean): Uint8Array {
  // A paste marker inside the text (even nested) would end bracketed paste early and run the rest as
  // typed input: no ESC or 8-bit CSI from the clipboard reaches the session.
  const body = Array.from(text, (c) => (c === "\x1b" || c === "\x9b" ? "" : c)).join("").replace(/\r?\n/g, "\r");
  return new TextEncoder().encode(bracketed ? `\x1b[200~${body}\x1b[201~` : body);
}

const isPasteKey = (e: KeyboardEvent) => e.type === "keydown" && e.shiftKey && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v";

type Status = { kind: "open" } | { kind: "reconnecting" } | { kind: "ended"; exitStatus: number | null };

type Screen = TerminalScreen;

/** What a kept terminal is made of: the xterm instance and its fit addon. */
interface KeptXterm {
  term: Terminal;
  fit: FitAddon;
  /** Opened into an element once; after that a view moves that element. */
  opened: boolean;
}

function makeXterm(theme: { background: string; foreground: string; cursor: string }): { payload: KeptXterm; dispose(): void } {
  const term = new Terminal({
    scrollback: SCROLLBACK_LINES,
    allowProposedApi: true,
    // The bundled face comes once it has loaded (the view's effect): xterm measures on a change.
    fontFamily: terminalLoadingFamily,
    theme,
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.loadAddon(new Unicode11Addon());
  term.unicode.activeVersion = "11";
  // A URL in the output is a link: a click opens it in a new tab, without an opener (M5g2).
  term.loadAddon(new WebLinksAddon(openLink));
  return { payload: { term, fit, opened: false }, dispose: () => term.dispose() };
}

export function TerminalView({ daemon, sessionId, active = true, daemonStatus = "online", focus = true, onFocusIn }: TerminalViewProps) {
  const t = useT();
  const { t: translate } = useTranslator();
  const theme = useTheme();
  const { orchestrator } = useApi();
  const online = daemonStatus === "online";
  const container = useRef<HTMLElement | null>(null);
  const [status, setStatus] = useState<Status>({ kind: "open" });
  const [refusal, setRefusal] = useState<MessageId | null>(null);
  const [screen, setScreen] = useState<Screen>(() => peekTerminal(sessionId)?.screen ?? "connecting");
  const [pasteRefused, setPasteRefused] = useState(false);
  // Typing while the connection is down is not sent (FR-009); say so until the stream is live again.
  const [inputRefused, setInputRefused] = useState(false);
  // Keys typed while the stream opens are held and sent once it is live; dropped ones are reported (#2232 FR-003).
  const [inputUnsent, setInputUnsent] = useState(false);
  // Switching sessions closes a hidden terminal's stream and reopens it from `next` when shown again.
  const activeRef = useRef(active);
  const focusRef = useRef(focus);
  focusRef.current = focus;
  const focusInRef = useRef(onFocusIn);
  focusInRef.current = onFocusIn;
  // The stream is open only while shown and the daemon is online.
  const streaming = active && online;
  const streamingRef = useRef(streaming);
  const shown = useRef<(active: boolean) => void>(() => undefined);
  // The translator changes with the locale; the stream effect must not restart for it.
  const gapText = useRef(translate);
  gapText.current = translate;
  const terminal = useRef<Terminal | null>(null);
  const colors = { background: theme.colors.surface, foreground: theme.colors.onSurface, cursor: theme.colors.primary };
  const colorsRef = useRef(colors);
  colorsRef.current = colors;

  useEffect(() => {
    // The kept terminal of this session, or a new one for another orchestrator or daemon (the registry
    // disposes the old). Its element moves into this view's container; its stream state says where to resume.
    const entry = acquireTerminal(sessionId, daemon, orchestrator, () => makeXterm(colorsRef.current));
    const kept = entry.payload as KeptXterm;
    const { term, fit } = kept;
    terminal.current = term;
    const mark = (next: Screen) => {
      entry.screen = next;
      setScreen(next);
    };
    mark(entry.screen);
    if (container.current) {
      // Back from another session: move the terminal's own element in (the component tests' host
      // instances are not DOM nodes and have no appendChild).
      if (kept.opened && term.element) container.current.appendChild?.(term.element);
      else term.open(container.current);
      kept.opened = true;
      exposeTerminal(container.current, term);
      term.options.theme = colorsRef.current;
    }
    // The user turns to this terminal: a pointer press on it, or a key typed into it. Not xterm's
    // textarea taking focus, which the browser also gives back when the window is focused again
    // (M5g2 review A F1): that would open a session nobody chose.
    const focusIn = () => focusInRef.current?.();
    term.element?.addEventListener("pointerdown", focusIn);
    term.textarea?.addEventListener("keydown", focusIn);

    let state: StreamState = entry.state;
    let handle: TerminalHandle | null = null;
    let off: () => void = () => undefined;
    let disposed = false;
    let pending: PendingInput = noPending;

    // Sends the held input once live, drops it with a note when the open failed or the stream went away.
    const settle = (failed = false) => {
      const outcome = settleInput(state, pending, failed);
      pending = outcome.pending;
      for (const data of outcome.send) send(data);
      if (outcome.unsent) setInputUnsent(true);
    };
    const sendSize = () => {
      if (entry.disposed) return;
      fit.fit();
      if (state.connection === "live") handle?.resize(term.cols, term.rows);
    };
    // Measured again with the bundled face, so the grid and the session's size follow its cells.
    void loadTerminalFont().then(() => {
      if (disposed || entry.disposed) return;
      term.options.fontFamily = terminalFontStack;
      sendSize();
    });
    const run = (actions: StreamAction[]) => {
      for (const action of actions) {
        if (action.type === "write") {
          term.write(action.data);
          if (action.data.length > 0) mark("output");
        } else if (action.type === "clear") {
          // A reset empties the screen: the placeholder shows again until new output (Review A M1b F6).
          term.reset();
          mark("empty");
        }
        else if (action.type === "gap") term.write(`\r\n${gapText.current("terminal.gap", { count: action.to - action.from })}\r\n`);
        else open(action.from);
      }
    };
    const open = (from?: TerminalPosition) => {
      off();
      handle?.close();
      const next = orchestrator.openTerminal({ daemon, session: sessionId }, from);
      handle = next;
      off = next.onOutput((event) => {
        if (disposed || entry.disposed || handle !== next) return;
        if (event.type === "refused") {
          // A closed terminal is not a busy daemon: say what happened and how to get it back.
          setRefusal(event.reason === "busy" ? "terminal.busy" : refusalMessage(event.reason));
          // The open failed, or the orchestrator closed a terminal whose input it could not pass on
          // (M3e): take no more input, so none reaches the process past the lost one, and drop what was
          // held with a note. Showing it again reopens it from where it was.
          if (state.connection === "opening") settle(true);
          if (state.connection === "opening" || (event.reason === "busy" && state.connection === "live")) {
            off();
            off = () => undefined;
            handle?.close();
            handle = null;
            state = { ...state, connection: "disconnected" };
          }
          return;
        }
        const wasLive = state.connection === "live";
        const step = onEvent(state, event);
        state = step.state;
        if (event.type === "output" && event.data.length > 0) mark("output");
        if (event.type === "opened") {
          mark(entry.screen === "output" ? "output" : "empty");
          setStatus({ kind: "open" });
          setRefusal(null);
          setInputRefused(false);
          setInputUnsent(false);
          if (!wasLive) sendSize();
        }
        if (event.type === "disconnected" && state.connection === "disconnected") setStatus({ kind: "reconnecting" });
        if (event.type === "ended") setStatus({ kind: "ended", exitStatus: event.exitStatus });
        run(step.actions);
        settle();
      });
    };
    // Back from another session: resume from where this terminal stopped (a new one starts at the beginning).
    if (state.connection === "ended") setStatus({ kind: "ended", exitStatus: state.exitStatus });
    else if (streamingRef.current) {
      const again = reopen(state);
      state = again.state;
      open(again.from);
    } else state = { ...state, connection: "disconnected" };
    shown.current = (now: boolean) => {
      if (!now) {
        off();
        off = () => undefined;
        handle?.close();
        handle = null;
        if (state.connection !== "ended") state = { ...state, connection: "disconnected" };
        // Keys held for the open that was abandoned are not sent when it is shown again.
        settle(true);
        return;
      }
      if (focusRef.current) term.focus();
      if (state.connection !== "disconnected") return;
      const again = reopen(state);
      state = again.state;
      open(again.from);
    };

    function send(data: Uint8Array) {
      if (state.connection === "opening" && handle) {
        pending = queueInput(pending, data);
        return;
      }
      const next = takeSerial(state);
      if (!next || !handle) {
        if (state.connection === "disconnected" && activeRef.current) setInputRefused(true);
        return;
      }
      state = next.state;
      handle.write(data, next.serial);
    }
    // The browser's own paste (Ctrl+V, the context menu) reaches xterm, which sends it through
    // onData as one write. "Paste" and Ctrl+Shift+V read the clipboard here, which may be refused.
    const paste = () => {
      if (typeof navigator === "undefined" || !navigator.clipboard?.readText) {
        setPasteRefused(true);
        return;
      }
      navigator.clipboard.readText().then(
        (text) => {
          if (disposed) return;
          setPasteRefused(false);
          if (text) send(pasteBytes(text, term.modes.bracketedPasteMode));
        },
        () => !disposed && setPasteRefused(true),
      );
    };
    const offPaste = registerPaste(sessionId, paste);
    term.attachCustomKeyEventHandler((e) => {
      // Alt+Up/Down step through the sessions (#2061 T089): xterm leaves them to the page.
      if (isSessionStepKey(e)) return false;
      if (!isPasteKey(e)) return true;
      // The browser would also paste into xterm's textarea: one paste, not two.
      e.preventDefault();
      paste();
      return false;
    });
    const typed = term.onData((data) => send(new TextEncoder().encode(data)));
    // Legacy mouse reports arrive as binary: one byte per character.
    const binary = term.onBinary((data) => send(Uint8Array.from(data, (c) => c.charCodeAt(0))));
    const offConnection = orchestrator.connection.subscribe((c) => {
      if (c.kind !== "connected" || state.connection !== "disconnected" || !streamingRef.current) return;
      const again = reopen(state);
      state = again.state;
      open(again.from);
    });
    const observer = typeof ResizeObserver === "function" ? new ResizeObserver(() => sendSize()) : null;
    if (observer && container.current) observer.observe(container.current);
    if (activeRef.current && focusRef.current) term.focus();

    return () => {
      shown.current = () => undefined;
      disposed = true;
      offPaste();
      term.element?.removeEventListener("pointerdown", focusIn);
      term.textarea?.removeEventListener("keydown", focusIn);
      observer?.disconnect();
      offConnection();
      typed.dispose();
      binary.dispose();
      terminal.current = null;
      off();
      handle?.close();
      // Detached, not disposed: the registry keeps the terminal, and a returning view resumes from `next`.
      if (state.connection !== "ended") state = { ...state, connection: "disconnected" };
      settle(true);
      entry.state = state;
    };
  }, [orchestrator, daemon, sessionId]);

  // Opened again by hand after Back/Forward: the shown terminal takes the keyboard now (T088). No
  // longer the terminal to type into (Back from the other of two panes, which stays shown): it gives
  // the keyboard up, so keys do not reach a session the header does not name (M5g2 review A F1).
  const hadFocus = useRef(focus);
  useEffect(() => {
    if (focus && !hadFocus.current && active) terminal.current?.focus();
    else if (!focus && hadFocus.current) terminal.current?.blur();
    hadFocus.current = focus;
  }, [focus, active]);

  useEffect(() => {
    activeRef.current = active;
    // Shown while the daemon is away (also at mount): say so; the next `opened` clears it.
    if (active && !online) setStatus((s) => (s.kind === "ended" ? s : { kind: "reconnecting" }));
    if (streamingRef.current === streaming) return;
    streamingRef.current = streaming;
    shown.current(streaming);
  }, [active, online, streaming]);

  // A theme switch recolours the open terminal; the stream stays open.
  useEffect(() => {
    if (terminal.current) terminal.current.options.theme = colors;
  }, [colors.background, colors.foreground, colors.cursor]);

  let note: string | null = null;
  if (daemonStatus === "needs-update" && status.kind !== "ended") note = t("terminal.daemonNeedsUpdate");
  else if (status.kind === "ended") note = status.exitStatus === null ? t("terminal.endedNoStatus") : t("terminal.ended", { status: status.exitStatus });
  else if (status.kind === "reconnecting") note = t("terminal.reconnecting");
  return (
    <View
      testID="terminal-view"
      accessibilityLabel={t("terminal.label")}
      role="region"
      aria-hidden={!active}
      style={active ? { flex: 1, gap: spacing.sm, minHeight: 320 } : { display: "none" }}
    >
      {note ? (
        <AppText testID="terminal-status" accessibilityRole="alert" tone="muted">
          {note}
        </AppText>
      ) : null}
      {inputRefused && (status.kind === "reconnecting" || refusal) ? (
        <AppText testID="terminal-input-refused" accessibilityRole="alert" role="caption" tone="danger">
          {t("terminal.inputRefused")}
        </AppText>
      ) : null}
      {inputUnsent ? (
        <AppText testID="terminal-input-unsent" accessibilityRole="alert" role="caption" tone="danger">
          {t("terminal.inputUnsent")}
        </AppText>
      ) : null}
      {pasteRefused ? (
        <AppText testID="terminal-paste-refused" accessibilityRole="alert" role="caption" tone="danger">
          {t("terminal.pasteRefused")}
        </AppText>
      ) : null}
      {refusal && screen === "output" ? (
        <AppText accessibilityRole="alert" role="caption" tone="danger">
          {t(refusal)}
        </AppText>
      ) : null}
      <View
        testID="terminal-frame"
        style={{ flex: 1, minHeight: 320, borderWidth: 1, borderColor: theme.colors.outlineVariant, borderRadius: theme.roundness * 3, backgroundColor: theme.colors.surface, padding: spacing.sm, overflow: "hidden" }}
      >
        <View ref={(node) => void (container.current = node as unknown as HTMLElement | null)} testID="terminal-screen" style={{ flex: 1, minHeight: 300 }} />
        {screen === "output" ? null : (
          <View pointerEvents="none" style={{ position: "absolute", top: 0, bottom: 0, start: 0, end: 0, alignItems: "center", justifyContent: "center", padding: spacing.md }}>
            <AppText
              testID="terminal-placeholder"
              accessibilityRole={refusal ? "alert" : undefined}
              live
              tone={refusal ? "danger" : "muted"}
              align="center"
            >
              {refusal ? t(refusal) : t(screen === "connecting" ? "terminal.connecting" : "terminal.noOutput")}
            </AppText>
          </View>
        )}
      </View>
    </View>
  );
}

/**
 * The end-to-end tests read the whole buffer (SC-004) as `el.xterm`: the DOM holds only the visible
 * rows. Only an e2e build (`EXPO_PUBLIC_E2E=1`, inlined at export) exposes it (M1b review).
 */
export function exposeTerminal(el: object, term: unknown, e2e: boolean = process.env.EXPO_PUBLIC_E2E === "1"): void {
  if (e2e) Object.defineProperty(el, "xterm", { value: term, configurable: true });
}
