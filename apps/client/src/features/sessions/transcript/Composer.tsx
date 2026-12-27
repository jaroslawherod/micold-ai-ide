// The prompt box under a transcript (#2061 T052): Enter sends, Alt+Enter or Shift+Enter makes a new line,
// Ctrl+Enter or Cmd+Enter sends too (#2208). On a touch-only device and on native Enter makes a new line and
// Send sends (platform/composerKeys). Nothing is sent while disconnected (FR-009); a refused prompt keeps
// its text and says so.
// Pictures are picked or dropped (#2061 T060), checked against the daemon's limits, and sent with it.
// One box (#2381 M5.4, R-COMP-1): the field above one row of controls: the Model, Mode and Effort chips and
// Attach as the same chip, quiet buttons for slash commands and the large editor, and Send, the one primary.
// The hint naming the keys shows only while the field is focused (2174 FR-028). On a phone, and on the
// desk under a waiting item, the row is one line that scrolls sideways, without the hint, so the box stays low.
// Up and Down step through the messages sent to the session (2376, useInputHistory).
import React, { useEffect, useRef, useState } from "react";
import { ScrollView, useWindowDimensions, View, type TextInputKeyPressEvent } from "react-native";
import { useTheme } from "react-native-paper";
import type { ContentEntry, DaemonId, PermissionMode, ReportedModel, SessionId } from "@micold/protocol";
import { isWide } from "../../../theme/layout";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppChip, AppText, AppTextField } from "../../../ui";
import type { AppTextFieldProps } from "../../../ui/AppTextField";
import { IconAction } from "../../../ui/IconAction";
import { BUTTON_HEIGHT } from "../../../ui/AppButton";
import { SplitSendButton } from "./SplitSendButton";
import { fieldCaret } from "../../../platform/caretLines";
import { enterSends } from "../../../platform/composerKeys";
import { useDraft } from "../../../platform/drafts";
import { isMac } from "../../../platform/keyboard";
import { errorKeyOf } from "../../../platform/api/errors";
import { onFileDrop, pickFiles as browserPick, type PickedFile } from "../../../platform/files";
import { admitPicture, promptImages } from "./attachments";
import { NO_PICTURES, useComposerDraft, useQueueTake } from "./composerDraft";
import { narrow, paletteQuery, terminalOnlyOf, type SlashCommand } from "./commands";
import { CommandPalette } from "./CommandPalette";
import { LargeEditor } from "./LargeEditor";
import { PictureChips } from "./PictureChips";
import { EffortChip, ModeChip, ModelChip } from "./SessionChoiceChips";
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
  /** Little height is left for it (the desk under a waiting item): the low layout a phone has. */
  tight?: boolean;
  /** The field shows one line instead of two, so that Send stays in view (#3001). */
  oneLine?: boolean;
  /** The prompt field, for what gives it the focus. */
  fieldRef?: AppTextFieldProps["fieldRef"];
}

export function Composer({ daemon, sessionId, model, models, resolvedModel, provider, effort, permissionMode, autoUnavailable, enabled, connected, entries = NO_ENTRIES, pickFiles = browserPick, onSend, tight = false, oneLine = false, fieldRef }: ComposerProps) {
  const t = useT();
  const theme = useTheme<AppTheme>();
  const wide = isWide(useWindowDimensions().width);
  const low = tight || !wide;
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
  const [highlight, setHighlight] = useState(0);
  // Escape closes the list for the text it was pressed on; typing opens it again.
  const [closedFor, setClosedFor] = useState<string | null>(null);
  const [terminalRefused, setTerminalRefused] = useState<Refused | null>(null);
  const query = closedFor === text ? null : paletteQuery(text);
  const rows = query === null ? [] : narrow(query);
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
  const dropZone = useRef<React.ComponentRef<typeof View>>(null);

  // The draft store's updater runs at once, so two picks or drops before a render each see the other's files.
  const attach = (files: PickedFile[]) => {
    if (files.length === 0) return;
    let refused: { id: MessageId; name: string } | null = null;
    setPictures((held) => {
      let next = held;
      for (const f of files) {
        const a = admitPicture(next, f.name, f.bytes);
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
    setHighlight(0);
    setTerminalRefused(null);
  };
  /** A text the history puts in the field: no edit, and it opens no command list (2376 FR-011). */
  const show = (next: string) => {
    setText(next);
    place({ start: next.length, end: next.length });
    setClosedFor(next);
    setTerminalRefused(null);
  };
  const pick = (c: SlashCommand) => {
    if (c.terminalOnly) {
      setTerminalRefused({ name: c.name, why: c.terminalOnly });
      return;
    }
    edit(`/${c.name} `);
    place(null);
  };

  const send = () => {
    if (!canSend) return;
    const prompt = text;
    const terminal = terminalOnlyOf(prompt);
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
          setHighlight((h) => (h + (key === "ArrowDown" ? 1 : rows.length - 1)) % rows.length);
          return;
        }
        if ((key === "Enter" && !altKey && !shiftKey) || key === "Tab") {
          stop();
          const row = rows[Math.min(highlight, rows.length - 1)];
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
  // The row of choices and actions.
  const controls = (
    <>
      <ModelChip daemon={daemon} sessionId={sessionId} model={model} models={models} resolved={resolvedModel} provider={provider} enabled={enabled} />
      <ModeChip daemon={daemon} sessionId={sessionId} mode={permissionMode} autoUnavailable={autoUnavailable ?? false} enabled={enabled} />
      <EffortChip daemon={daemon} sessionId={sessionId} effort={effort} enabled={enabled} />
      <AppChip testID="composer-attach" label={t("composer.attach")} accessibilityLabel={t("attach.action")} onPress={choosePicture} disabled={idle} />
      {/* A phone takes the full target (R-DENS-1). */}
      <IconAction compact={wide} testID="composer-commands" icon="slash-forward" label={t("composer.commands")} onPress={slash} disabled={idle || text !== ""} />
      <IconAction compact={wide} testID="composer-expand" icon="arrow-expand" label={t("editor.open")} onPress={() => setEditing(true)} disabled={idle || taking} />
    </>
  );
  return (
    <View testID="composer" ref={dropZone} style={{ gap: spacing.xs }}>
      <View testID="composer-bar" style={{ borderRadius: shape.large, borderWidth: 1, borderColor: focused ? theme.colors.primary : theme.colors.outlineVariant, backgroundColor: theme.extraColors.surfaceContainerLow, paddingHorizontal: low ? spacing.xs : spacing.sm, paddingVertical: tight ? 0 : low ? spacing.xs : spacing.sm, gap: low ? 0 : spacing.xs }}>
        <AppTextField
          bare
          multiline
          testID="composer-input"
          fieldRef={fieldRef}
          {...(oneLine ? { numberOfLines: 1 } : {})}
          label={t("composer.label")}
          placeholder={t("composer.placeholder")}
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
        <PictureChips testID="composer-pictures" chipTestID="composer-picture" names={pictures.map((p) => p.name)} onDrop={drop} />
        <View testID="composer-actions" style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.xs }}>
          {!low ? (
            <View style={{ flex: 1, flexDirection: "row", flexWrap: "wrap", alignItems: "center", alignContent: "center", minHeight: BUTTON_HEIGHT, gap: spacing.xs }}>
              {controls}
              {/* The hint keeps its room while unfocused, so a blur (a click on a chip) moves nothing; with no
                  room left on the line it goes under the chips. */}
              {sendsOnEnter ? (
                <View aria-hidden={!focused} style={{ flexGrow: 1, flexShrink: 1, alignItems: "flex-end", opacity: focused ? 1 : 0 }}>
                  <AppText testID={focused ? "composer-hint" : undefined} role="caption" tone="muted">
                    {t("composer.hint", { key: isMac() ? "Option" : "Alt" })}
                  </AppText>
                </View>
              ) : null}
            </View>
          ) : (
            // One line that scrolls sideways, so the box stays low.
            <ScrollView horizontal keyboardShouldPersistTaps="handled" style={{ flex: 1 }} contentContainerStyle={{ alignItems: "center", gap: spacing.xs }}>
              {controls}
            </ScrollView>
          )}
          <SplitSendButton options={[{ id: "send", label: t("composer.send") }]} onSend={send} label={t("composer.send")} optionsLabel={t("composer.sendOptions")} busy={busy || taking} disabled={!canSend} />
        </View>
      </View>
      {query !== null ? <CommandPalette rows={rows} highlighted={Math.min(highlight, Math.max(rows.length - 1, 0))} onPick={pick} /> : null}
      {connected ? null : (
        <AppText role="caption" tone="muted">
          {t("composer.disconnected")}
        </AppText>
      )}
      {refusal ? (
        <View accessible accessibilityRole="alert">
          <AppText testID="composer-attach-refused" role="caption" tone="danger">
            {t(refusal.id, { name: refusal.name })}
          </AppText>
        </View>
      ) : null}
      {autoUnavailable ? (
        <View accessible accessibilityRole="alert">
          <AppText testID="mode-auto-unavailable" role="caption">
            {t("mode.autoUnavailable")}
          </AppText>
        </View>
      ) : null}
      {terminalRefused ? (
        <View accessible accessibilityRole="alert">
          <AppText role="caption" tone="danger">{t("commands.refused", { name: terminalRefused.name, why: t(terminalRefused.why) })}</AppText>
        </View>
      ) : null}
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
      {failure ? (
        <View accessible accessibilityRole="alert">
          <AppText role="caption" tone="danger">{t("composer.failed")}</AppText>
          <AppText role="caption" tone="danger">{t(failure)}</AppText>
        </View>
      ) : null}
    </View>
  );
}
