// The prompt box under a transcript (#2061 T052): Enter sends, Alt+Enter or Shift+Enter makes a new line,
// Ctrl+Enter or Cmd+Enter sends too (#2208). On a touch-only device and on native Enter makes a new line and
// Send sends (platform/composerKeys). Nothing is sent while disconnected (FR-009); a refused prompt keeps
// its text and says so.
// Pictures are picked or dropped (#2061 T060), checked against the daemon's limits, and sent with it.
// One bordered box as wide as its pane (#3030, replacing #2296's bar): the field, and under it one row of
// controls (#2381 M5.4, R-COMP-1). With room for it the row has them all (attach, commands, mode, effort, model,
// expand, send); a narrower box keeps the model and Send and has the rest in "+". While a turn runs, Stop is before
// them (#3001). What the composer says about a message
// (refusals, pictures, commands, the hint naming the keys while the field is focused, 2174 FR-028) is above
// the box, in an area that scrolls, so that the row never moves under the pointer.
// `/model` and `/effort` are not sent (#2333): alone they open that choice's menu, with an argument they pick.
// Up and Down step through the messages sent to the session (2376, useInputHistory).
import React, { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ScrollView, useWindowDimensions, View, type TextInputKeyPressEvent } from "react-native";
import { useTheme } from "react-native-paper";
import type { ContentEntry, DaemonId, PermissionMode, ReportedModel, SessionCommand, SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import type { AppTheme } from "../../../theme/buildTheme";
import { COMPOSER_COMMAND_MIN, COMPOSER_NOTES_MAX_SHARE, COMPOSER_NOTES_MIN, COMPOSER_NOTICE_MIN, COMPOSER_ROW_MIN, COMPOSER_STOP_MIN, isWide, YIELDS } from "../../../theme/layout";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppChip, AppText, AppTextField, type TextTone } from "../../../ui";
import type { AppTextFieldProps } from "../../../ui/AppTextField";
import { BUTTON_HEIGHT } from "../../../ui/AppButton";
import { COMPACT_TARGET, ICON_TARGET, IconAction } from "../../../ui/IconAction";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import { SplitSendButton } from "./SplitSendButton";
import { fieldCaret } from "../../../platform/caretLines";
import { enterSends } from "../../../platform/composerKeys";
import { useDraft } from "../../../platform/drafts";
import { isMac } from "../../../platform/keyboard";
import { errorKeyOf } from "../../../platform/api/errors";
import { reveal, type Measurable } from "../../../platform/reveal";
import { onFileDrop, pickFiles as browserPick, type PickedFile } from "../../../platform/files";
import { admitPicture, promptImages } from "./attachments";
import { NO_PICTURES, useComposerDraft, useQueueTake } from "./composerDraft";
import { appCommandOf, commandKey, menuCommands, narrow, paletteQuery, terminalOnlyOf, type AppCommand, type SlashCommand } from "./commands";
import type { MenuHandle } from "../../../ui/useMenuOverlay";
import { CommandPalette } from "./CommandPalette";
import { LargeEditor } from "./LargeEditor";
import { ChoiceChip } from "./ChoiceChip";
import { PictureChips } from "./PictureChips";
import { useEffortChoice, useModeChoice, useModelChoice, type SessionChoice } from "./SessionChoiceChips";
import { Stopping, TurnControl, type RunningTurn } from "./TurnStrip";
import { useInputHistory } from "./useInputHistory";

/** On the web the key event carries its modifiers. */
type KeyPress = TextInputKeyPressEvent & {
  nativeEvent: { ctrlKey?: boolean; metaKey?: boolean; altKey?: boolean; shiftKey?: boolean; isComposing?: boolean; keyCode?: number };
  preventDefault?(): void;
};

/** A terminal-only command that was typed to be sent: not sent, and why. */
type Refused = { name: string; why: MessageId };
type Caret = { start: number; end: number };

const NO_ENTRIES: readonly ContentEntry[] = [];
/** Between the notes and the box. */
const GAP = spacing.xs;
/** Stop's icon in the wide row, with the gap before it. */
const STOP_ROOM = COMPACT_TARGET + spacing.xs;
/** The box's row of controls with the padding and the border under it, in its highest form: "+" on a phone. */
const ROW_HEIGHT = ICON_TARGET + spacing.xs + 1;

export interface ComposerProps {
  daemon: DaemonId;
  sessionId: SessionId;
  /** The session row's model; absent is the CLI's default (#2344 FR-003). */
  model?: string | undefined;
  /** The models the agent reported it accepts and the full id it runs (#1737). */
  models?: readonly ReportedModel[] | undefined;
  resolvedModel?: string | undefined;
  /** The session row's provider id (#1737): the fallback model list is its own. */
  provider?: string | undefined;
  /** The session row's effort level; absent is the agent's default (#2061 T057). */
  effort?: string | undefined;
  /** The session row's permission mode; absent is Default (#2206 FR-013). */
  permissionMode?: PermissionMode | undefined;
  /** The CLI fell back from Auto to Default when it launched (#2206 FR-009): the notice says so. */
  autoUnavailable?: boolean | undefined;
  /** False while sending is not possible (disconnected, or the transcript ended). */
  enabled: boolean;
  connected: boolean;
  /** The session's transcript, which the input history is read from (2376). */
  entries?: readonly ContentEntry[];
  /** The file picker; the browser's by default. */
  pickFiles?: () => Promise<PickedFile[]>;
  /** Called when a prompt is sent, before the orchestrator answers. */
  onSend?: () => void;
  /** The coordinator whose session this is (#3030 FR-006): the empty field's prompt names it. */
  coordinator?: string | undefined;
  /** The height the whole composer may take at most; unknown before the first layout. */
  room?: number | undefined;
  /** Told whether the notes hold more than their status line. */
  onNotes?: (shown: boolean) => void;
  /** The turn in progress (#3001): the row has its Stop beside Send. */
  turn?: RunningTurn | null;
  /** The session's own command list (#2351); null while it has reported none: the fixed list. */
  commands?: readonly SessionCommand[] | null;
  /** The prompt field, for what gives it the focus. */
  fieldRef?: AppTextFieldProps["fieldRef"];
}

/** A line the composer says about the message, scrolled into view when it appears. */
function Note({ testID, tone = "danger", onAppear, children }: { testID?: string; tone?: TextTone; onAppear(node: Measurable | null): void; children: string }) {
  const node = useRef<React.ComponentRef<typeof View>>(null);
  useEffect(() => onAppear(node.current as unknown as Measurable | null), [children, onAppear]);
  return (
    <View ref={node} accessible accessibilityRole="alert">
      <AppText role="caption" tone={tone} {...(testID ? { testID } : {})}>
        {children}
      </AppText>
    </View>
  );
}

/** Tells `onAppear` when it appears, and again when `of` changes. */
function Shown({ of, onAppear, children }: { of: unknown; onAppear(node: Measurable | null): void; children: ReactNode }) {
  const node = useRef<React.ComponentRef<typeof View>>(null);
  useEffect(() => onAppear(node.current as unknown as Measurable | null), [of, onAppear]);
  return <View ref={node}>{children}</View>;
}

/** A session choice as a chip; `short` shows the value alone. */
const Choice = ({ testID, choice: c, short = false, menu }: { testID: string; choice: SessionChoice; short?: boolean; menu?: React.Ref<MenuHandle> }) => (
  <ChoiceChip testID={testID} label={c.label} {...(short ? { text: c.text } : {})} value={c.value} options={c.options} onChange={c.onChange} repick={c.repick} disabled={c.disabled} {...(menu ? { menu } : {})} />
);

/** A session choice as an entry of the "+" menu. */
const entry = (id: string, icon: string, { label, value, options, onChange, repick, disabled }: SessionChoice) => ({ id, icon, label, disabled, choices: { value, options, onChange, repick } });

export function Composer({ daemon, sessionId, model, models, resolvedModel, provider, effort, permissionMode, autoUnavailable, enabled, connected, entries = NO_ENTRIES, pickFiles = browserPick, onSend, coordinator, room, onNotes, turn = null, commands = null, fieldRef }: ComposerProps) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const { orchestrator } = useApi();
  // The message being written outlives a remount of the page (#2989).
  const { text, setText, pictures, setPictures } = useComposerDraft(sessionId);
  const [refusal, setRefusal] = useState<{ id: MessageId; name: string } | null>(null);
  // A send in flight follows its draft, so that a remount does not send the message a second time (#2989).
  const [busy, setBusy] = useDraft(`prompt-busy:${sessionId}`, false);
  // A message on its way back into the prompt: sending or a copy in the large editor would lose it (#3001).
  const taking = useQueueTake(sessionId)[0] !== null;
  const [failure, setFailure] = useDraft<MessageId | null>(`prompt-failure:${sessionId}`, null);
  const [editing, setEditing] = useState(false);
  const [focused, setFocused] = useState(false);
  const mode = useModeChoice({ daemon, sessionId, mode: permissionMode, autoUnavailable: autoUnavailable ?? false, enabled });
  const level = useEffortChoice({ daemon, sessionId, effort, enabled });
  const modelChoice = useModelChoice({ daemon, sessionId, model, models, resolved: resolvedModel, provider, enabled });
  // The box's own width decides its form; until it is laid out, the window's.
  const { width: windowWidth } = useWindowDimensions();
  const [box, setBox] = useState<{ width: number; height: number } | undefined>(undefined);
  const wide = (box?.width ?? windowWidth) >= COMPOSER_ROW_MIN;
  // "+" has its full target on a phone (R-DENS-1): Send is centred on it.
  const compact = isWide(windowWidth);
  const rowHeight = compact ? BUTTON_HEIGHT : ICON_TARGET;
  const [notesHeight, setNotesHeight] = useState(0);
  const scroll = useRef<React.ComponentRef<typeof ScrollView>>(null);
  // The highlighted row, by `commandKey`: a list that changes under the menu keeps it where it still is.
  const [highlight, setHighlight] = useState<string | null>(null);
  // Escape closes the list for the text it was pressed on; typing opens it again.
  const [closedFor, setClosedFor] = useState<string | null>(null);
  const [terminalRefused, setTerminalRefused] = useState<Refused | null>(null);
  // Why a typed `/model` or `/effort` argument was not taken (#2333).
  const [argRefused, setArgRefused] = useState<{ id: MessageId; params?: Record<string, string> | undefined } | null>(null);
  const modelMenu = useRef<MenuHandle>(null);
  const effortMenu = useRef<MenuHandle>(null);
  const moreMenu = useRef<MenuHandle>(null);
  // The app's own commands open no list: it would say that they are sent as typed.
  const query = closedFor === text || appCommandOf(text) ? null : paletteQuery(text);
  const menu = useMemo(() => menuCommands(commands), [commands]);
  const rows = query === null ? [] : narrow(menu, query);
  const highlighted = Math.max(0, rows.findIndex((r) => commandKey(r) === highlight));
  const sendsOnEnter = enterSends();
  const canSend = enabled && !busy && !taking && text.trim() !== "";
  // The caret, so Alt+Enter can add a line where it is; unknown until the field reports it.
  const caret = useRef<Caret | null>(null);
  // Where the composer puts the caret, until the field reports one. A report is never handed back as
  // `selection`: a render that comes after the browser moved the caret on would undo that move (Firefox).
  const [placed, setPlaced] = useState<Caret | null>(null);
  const place = (next: Caret | null) => {
    caret.current = next;
    setPlaced(next);
  };
  const history = useInputHistory(entries);
  // What the notes said last: brought into view, also when their area changes height a moment later.
  const latest = useRef<Measurable | null>(null);
  const bringUp = useCallback((node: Measurable | null) => {
    latest.current = node;
    reveal(node);
  }, []);
  const dropZone = useRef<React.ComponentRef<typeof View>>(null);

  // The draft store's updater runs at once, so two picks or drops before a render each see the other's files.
  const attach = (files: PickedFile[]) => {
    if (files.length === 0) return;
    let refused: { id: MessageId; name: string } | null = null;
    setPictures((held) => {
      let next = held;
      for (const f of files) {
        const a = f.unreadable ? ({ ok: false, refusal: "attach.unreadable", name: f.name } as const) : admitPicture(next, f.name, f.bytes);
        if (a.ok) next = [...next, a.picture];
        else refused ??= { id: a.refusal, name: a.name };
      }
      return next;
    });
    setRefusal(refused);
  };
  const drop = (i: number) => setPictures((now) => now.filter((_, j) => j !== i));
  const attachRef = useRef(attach);
  attachRef.current = attach;
  useEffect(() => onFileDrop(dropZone.current, (files) => attachRef.current(files)), []);

  const edit = (next: string) => {
    history.edited(next);
    setClosedFor(null);
    setText(next);
    setHighlight(null);
    setTerminalRefused(null);
    setArgRefused(null);
  };
  /** A text the history puts in the field: no edit, and it opens no command list (2376 FR-011). */
  const show = (next: string) => {
    setText(next);
    place({ start: next.length, end: next.length });
    setClosedFor(next);
    setTerminalRefused(null);
    setArgRefused(null);
  };
  const pick = (c: SlashCommand) => {
    if (c.terminalOnly) {
      setTerminalRefused({ name: c.name, why: c.terminalOnly });
      return;
    }
    edit(`/${c.name} `);
    place(null);
  };

  /** `/model` or `/effort`; the draft stays while its choice cannot take it. */
  const runCommand = ({ name, arg }: AppCommand) => {
    const choice = name === "model" ? modelChoice : level;
    if (arg === "") {
      if (choice.disabled) return;
      if (name === "model") modelMenu.current?.open();
      else if (wide) effortMenu.current?.open();
      else moreMenu.current?.open("composer-menu-effort");
    } else {
      const typed = choice.type(arg);
      if (typed === "busy") return;
      if (typed !== "done") {
        setArgRefused({ id: typed.refused, params: typed.params });
        return;
      }
    }
    edit("");
    place(null);
  };

  const send = () => {
    if (!canSend) return;
    const prompt = text;
    const command = appCommandOf(prompt);
    if (command) {
      runCommand(command);
      return;
    }
    const terminal = terminalOnlyOf(menu, prompt);
    if (terminal?.terminalOnly) {
      setTerminalRefused({ name: terminal.name, why: terminal.terminalOnly });
      return;
    }
    const sent = pictures;
    setBusy(true);
    setFailure(null);
    onSend?.();
    const recorded = history.sending(prompt);
    orchestrator.sendPrompt({ daemon, session: sessionId }, prompt, promptImages(sent)).then(
      () => {
        setBusy(false);
        recorded.accepted();
        setText((now) => (now === prompt ? "" : now));
        place(null);
        setPictures((now) => (now === sent ? NO_PICTURES : now));
        setRefusal(null);
      },
      (err: unknown) => {
        setBusy(false);
        recorded.refused();
        setFailure(errorKeyOf(err));
      },
    );
  };

  /** A new line at the caret, replacing any selection (Alt+Enter: a browser adds none of its own). */
  const insertNewline = () => {
    const start = Math.min(caret.current?.start ?? text.length, text.length);
    const end = Math.min(caret.current?.end ?? text.length, text.length);
    edit(`${text.slice(0, start)}\n${text.slice(end)}`);
    place({ start: start + 1, end: start + 1 });
  };

  const onKeyPress = (e: KeyPress) => {
    const { key, ctrlKey, metaKey, altKey, shiftKey, isComposing, keyCode } = e.nativeEvent;
    // An IME's Enter confirms its candidate; it is not the user's.
    if (isComposing || keyCode === 229) return;
    if (query !== null && !(ctrlKey || metaKey)) {
      const stop = () => e.preventDefault?.();
      if (key === "Escape") {
        stop();
        setClosedFor(text);
        return;
      }
      if (rows.length > 0) {
        if (key === "ArrowDown" || key === "ArrowUp") {
          stop();
          const step = key === "ArrowDown" ? 1 : rows.length - 1;
          setHighlight((h) => {
            const at = Math.max(0, rows.findIndex((r) => commandKey(r) === h));
            return commandKey(rows[(at + step) % rows.length]!);
          });
          return;
        }
        if ((key === "Enter" && !altKey && !shiftKey) || key === "Tab") {
          stop();
          const row = rows[highlighted];
          if (row) pick(row);
          return;
        }
      }
    }
    if ((key === "ArrowUp" || key === "ArrowDown") && !(ctrlKey || metaKey || altKey || shiftKey || busy)) {
      const at = Math.min(caret.current?.start ?? text.length, text.length);
      const step = history.step(key, text, fieldCaret(e.target) ?? { text, start: at, end: Math.min(caret.current?.end ?? at, text.length), field: null });
      if (!step.taken) return;
      e.preventDefault?.();
      if (step.show !== undefined) show(step.show);
      return;
    }
    if (key !== "Enter") return;
    if (ctrlKey || metaKey) {
      e.preventDefault?.();
      send();
    } else if (altKey) {
      e.preventDefault?.();
      insertNewline();
    } else if (!shiftKey && sendsOnEnter) {
      e.preventDefault?.();
      send();
    }
  };

  const idle = !enabled || busy;
  const choosePicture = () => void pickFiles().then((files) => attachRef.current(files));
  const slash = () => {
    if (!idle && text === "") edit("/");
  };
  const refusals = [mode.refusal, level.refusal, modelChoice.refusal].filter((x) => x !== null);
  const notice = failure !== null || refusal !== null || terminalRefused !== null || argRefused !== null || !!autoUnavailable || refusals.length > 0 || pictures.length > 0;
  const shown = notice || query !== null;
  useEffect(() => onNotes?.(shown), [shown, onNotes]);
  useEffect(() => () => onNotes?.(false), [onNotes]);
  // The command list takes the box's room: the field stays in view while one types there. A browser brings it into
  // view on focus alone, before the list is there, and WebKit not always.
  const typesCommand = focused && query !== null;
  useEffect(() => {
    if (typesCommand) scroll.current?.scrollTo({ y: 0, animated: false });
  }, [typesCommand]);
  // The status line keeps its height where Enter sends, so a blur (a click on Send) moves nothing.
  // A row without room for Stop's words has "Stopping…" here (#3001).
  // Stop takes no width from the wide row, so that a turn wraps nothing, however wide the words are: it is over the end of the
  // row's last line, which is the model chip's. The chip gives way to Stop's icon, and Stop has its word only where the
  // measured widths leave it room. What is measured here does not depend on the turn, or it would go back and forth.
  const [line, setLine] = useState<{ width: number; chip: number; wraps: boolean }>({ width: 0, chip: 0, wraps: false });
  const measured = (next: Partial<typeof line>) => setLine((now) => ({ ...now, ...next }));
  const [wordWidth, setWordWidth] = useState<Record<string, number>>({});
  const word = t(turn?.stopping ? "turn.stopping" : "turn.stop");
  const wordFits = !line.wraps && (line.width === 0 || line.width - line.chip >= (wordWidth[word] ?? 0) + spacing.xs);
  const shortStop = (box?.width ?? windowWidth) < COMPOSER_STOP_MIN || !wordFits;
  const overStop = turn !== null && turn.stop !== "overdue" && line.width > STOP_ROOM;
  // A share, not px: a browser leaves it out of the chip's own width, by which the row wraps.
  const modelMax = overStop ? (`${(100 * (line.width - STOP_ROOM)) / line.width}%` as const) : "100%";
  const stopping = turn !== null && turn.stopping && turn.stop !== "overdue" && shortStop && compact;
  const status = sendsOnEnter || !connected || stopping;
  // The notes keep their least height as long as the box has its own (a reported height is rounded: 1 px less),
  // and take at most a share of the room. With less room than that, one whole notice or command stays in view, and
  // the box scrolls behind its row of controls.
  const statusHeight = status ? theme.fonts.bodySmall.lineHeight + GAP : 0;
  const one = shown ? Math.min(notesHeight - statusHeight, query === null ? COMPOSER_NOTICE_MIN : COMPOSER_COMMAND_MIN + (rows[highlighted]?.description ? theme.fonts.bodySmall.lineHeight : 0)) : 0;
  const left = room === undefined || !box ? Infinity : Math.max(room - box.height - GAP - 1, Math.min(one, room - GAP - ROW_HEIGHT));
  const least = Math.max(0, Math.min(notesHeight, COMPOSER_NOTES_MIN, left));
  const most = room === undefined ? undefined : Math.max(least, room * COMPOSER_NOTES_MAX_SHARE);
  const expand = () => setEditing(true);
  return (
    <View testID="composer" ref={dropZone} style={{ flexShrink: 1, minHeight: 0, gap: GAP }}>
      {shown || status ? (
        // It gives way before the box does, down to its least height.
        <ScrollView
          testID="composer-notes"
          onContentSizeChange={(_, height) => setNotesHeight(height)}
          onLayout={() => reveal(latest.current)}
          style={{ flexGrow: 0, flexShrink: YIELDS, minHeight: least, maxHeight: most }}
          contentContainerStyle={{ gap: spacing.xs }}
        >
          {failure ? (
            <Shown of={failure} onAppear={bringUp}>
              <AppBanner testID="composer-failed" tone="error" text={`${t("composer.failed")} ${t(failure)}`} />
            </Shown>
          ) : null}
          {refusal ? (
            <Note testID="composer-attach-refused" onAppear={bringUp}>
              {t(refusal.id, { name: refusal.name })}
            </Note>
          ) : null}
          {terminalRefused ? <Note onAppear={bringUp}>{t("commands.refused", { name: terminalRefused.name, why: t(terminalRefused.why) })}</Note> : null}
          {argRefused ? (
            <Note testID="composer-command-refused" onAppear={bringUp}>
              {t(argRefused.id, argRefused.params)}
            </Note>
          ) : null}
          {autoUnavailable ? (
            <Note testID="mode-auto-unavailable" tone="default" onAppear={bringUp}>
              {t("mode.autoUnavailable")}
            </Note>
          ) : null}
          {refusals.map((r) => (
            <Note key={r.title} onAppear={bringUp}>
              {`${t(r.title)} ${t(r.failure)}`}
            </Note>
          ))}
          {pictures.length > 0 ? (
            <Shown of={pictures.length} onAppear={bringUp}>
              <PictureChips testID="composer-pictures" chipTestID="composer-picture" names={pictures.map((p) => p.name)} onDrop={drop} />
            </Shown>
          ) : null}
          {query !== null ? <CommandPalette rows={rows} highlighted={highlighted} onPick={pick} onHighlight={bringUp} /> : null}
          {status ? (
            <View testID="composer-status" style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.sm, minHeight: theme.fonts.bodySmall.lineHeight }}>
              {connected ? null : <AppText role="caption" tone="muted">{t("composer.disconnected")}</AppText>}
              {stopping ? <Stopping /> : null}
              <View style={{ flexGrow: 1 }} />
              {sendsOnEnter && focused ? (
                <AppText testID="composer-hint" role="caption" tone="muted">
                  {t("composer.hint", { key: isMac() ? "Option" : "Alt" })}
                </AppText>
              ) : null}
            </View>
          ) : null}
        </ScrollView>
      ) : null}
      {/* Only a window too low for the box itself, or for it and one notice, scrolls it: to its row of controls, but not away from the field
          while one types there. */}
      <ScrollView ref={scroll} testID="composer-scroll" onLayout={() => (focused ? undefined : scroll.current?.scrollToEnd({ animated: false }))} style={{ flexGrow: 0, flexShrink: 1 }}>
        <View
          testID="composer-box"
          onLayout={(e) => setBox({ width: e.nativeEvent.layout.width, height: e.nativeEvent.layout.height })}
          style={{ borderWidth: 1, borderRadius: shape.large, borderColor: focused ? theme.colors.primary : theme.colors.outlineVariant, backgroundColor: theme.extraColors.surfaceContainerLow, padding: wide ? spacing.sm : spacing.xs, gap: wide ? spacing.xs : 0 }}
        >
          <AppTextField
            bare
            multiline
            testID="composer-input"
            fieldRef={fieldRef}
            label={t("composer.label")}
            placeholder={coordinator === undefined ? t("composer.placeholder") : t("composer.placeholderCoordinator", { name: coordinator })}
            value={text}
            onChangeText={edit}
            onKeyPress={onKeyPress}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            onSelectionChange={(e) => {
              caret.current = e.nativeEvent.selection;
              setPlaced(null);
              // On the web the event carries the field's text too, whose line breaks are always one character.
              history.selected(e.nativeEvent.selection, (e.nativeEvent as { text?: string }).text?.length);
            }}
            {...(placed ? { selection: placed } : {})}
          />
          <View testID="composer-actions" style={{ flexDirection: "row", alignItems: "flex-end", gap: spacing.xs }}>
            <View onLayout={(e) => measured({ wraps: e.nativeEvent.layout.height > rowHeight + 1 })} style={{ flex: 1, minWidth: 0, minHeight: rowHeight, flexDirection: "row", flexWrap: wide ? "wrap" : "nowrap", alignItems: "center", alignContent: "center", gap: spacing.xs }}>
              {wide ? (
                <>
                  <AppChip testID="composer-attach" label={t("composer.attach")} accessibilityLabel={t("attach.action")} onPress={choosePicture} disabled={idle} />
                  <AppChip testID="composer-commands" label={t("composer.commandsShort")} accessibilityLabel={t("composer.commands")} onPress={slash} disabled={idle || text !== ""} />
                  <Choice testID="mode-chip" choice={mode} />
                  <Choice testID="effort-chip" choice={level} menu={effortMenu} />
                </>
              ) : (
                <OverflowMenu
                  testID="composer-menu"
                  menu={moreMenu}
                  icon="plus"
                  compact={compact}
                  label={t("composer.menu")}
                  items={[
                    { id: "composer-menu-attach", label: t("attach.action"), icon: "paperclip", disabled: idle, onPress: choosePicture },
                    { id: "composer-menu-commands", label: t("composer.commands"), icon: "slash-forward", disabled: idle || text !== "", onPress: slash },
                    entry("composer-menu-mode", "shield-check-outline", mode),
                    entry("composer-menu-effort", "speedometer", level),
                    { id: "composer-menu-expand", label: t("editor.open"), icon: "arrow-expand", disabled: idle || taking, onPress: expand },
                  ]}
                />
              )}
              {wide ? (
                <View onLayout={(e) => measured({ width: e.nativeEvent.layout.width })} style={{ flexDirection: "row", flexGrow: 1, flexShrink: 1, minWidth: 0, maxWidth: "100%" }}>
                  <View onLayout={(e) => measured({ chip: e.nativeEvent.layout.width })} style={{ flexDirection: "row", flexShrink: 1, minWidth: 0, maxWidth: modelMax }}>
                    <Choice testID="model-chip" choice={modelChoice} menu={modelMenu} />
                  </View>
                </View>
              ) : (
                <Choice testID="model-chip" choice={modelChoice} menu={modelMenu} short />
              )}
            </View>
            <View style={{ flexDirection: "row", alignItems: "center", minHeight: rowHeight, gap: spacing.xs }}>
              {turn && wide ? (
                // Of no width: its content ends where the chips' lines do.
                <View style={{ width: 0, marginEnd: -spacing.xs, flexDirection: "row", justifyContent: "flex-end" }}>
                  <View onLayout={(e) => (shortStop ? undefined : setWordWidth((now) => ({ ...now, [word]: e.nativeEvent.layout.width })))} style={{ flexShrink: 0, marginEnd: spacing.xs }}>
                    <TurnControl turn={turn} short={shortStop} compact={compact} />
                  </View>
                </View>
              ) : turn ? (
                <TurnControl turn={turn} short compact={compact} />
              ) : null}
              {wide ? <IconAction compact testID="composer-expand" icon="arrow-expand" label={t("editor.open")} onPress={expand} disabled={idle || taking} /> : null}
              <SplitSendButton options={[{ id: "send", label: t("composer.send") }]} onSend={send} label={t("composer.send")} optionsLabel={t("composer.sendOptions")} busy={busy || taking} disabled={!canSend} />
            </View>
          </View>
        </View>
      </ScrollView>
      {mode.dialog}
      {level.dialog}
      {modelChoice.dialog}
      {editing ? (
        <LargeEditor
          initial={text}
          onCancel={() => setEditing(false)}
          onDone={(next) => {
            edit(next);
            place(null);
            setEditing(false);
          }}
        />
      ) : null}
    </View>
  );
}
