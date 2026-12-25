// The prompt box under a transcript (#2061 T052): Enter sends, Alt+Enter or Shift+Enter makes a new line,
// Ctrl+Enter or Cmd+Enter sends too (#2208). On a touch-only device and on native Enter makes a new line and
// Send sends (platform/composerKeys). Nothing is sent while disconnected (FR-009); a refused prompt keeps
// its text and says so.
// Pictures are picked or dropped (#2061 T060), checked against the daemon's limits, and sent with it.
// One bar (#2296 FR-005): a round "+" menu (attach, slash commands, mode, effort, expand), a pill field with
// quiet icon buttons, and a split Send. The Model chip always shows in the row below the bar (#2344 FR-001);
// the mode and effort chips open from the menu into that row;
// the hint naming the keys shows only while the field is focused (2174 FR-028).
// Up and Down step through the messages sent to the session (2376, useInputHistory).
import React, { useEffect, useRef, useState } from "react";
import { View, type TextInputKeyPressEvent } from "react-native";
import { Chip, Text, TextInput, useTheme } from "react-native-paper";
import type { ContentEntry, DaemonId, PermissionMode, ReportedModel, SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { shape, spacing } from "../../../theme/tokens.generated";
import { IconAction } from "../../../ui/IconAction";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import { SplitSendButton } from "./SplitSendButton";
import { fieldCaret } from "../../../platform/caretLines";
import { enterSends } from "../../../platform/composerKeys";
import { useDraft } from "../../../platform/drafts";
import { isMac } from "../../../platform/keyboard";
import { errorKeyOf } from "../../../platform/api/errors";
import { onFileDrop, pickFiles as browserPick, type PickedFile } from "../../../platform/files";
import { admitPicture, promptImages, type Picture } from "./attachments";
import { narrow, paletteQuery, terminalOnlyOf, type SlashCommand } from "./commands";
import { CommandPalette } from "./CommandPalette";
import { LargeEditor } from "./LargeEditor";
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
const NO_PICTURES: Picture[] = [];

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
}

export function Composer({ daemon, sessionId, model, models, resolvedModel, provider, effort, permissionMode, autoUnavailable, enabled, connected, entries = NO_ENTRIES, pickFiles = browserPick, onSend }: ComposerProps) {
  const t = useT();
  const theme = useTheme();
  const { orchestrator } = useApi();
  // The message being written outlives a remount of the page (#2989).
  const [text, setText] = useDraft(`prompt:${sessionId}`, "");
  const [pictures, setPictures] = useDraft(`prompt-pictures:${sessionId}`, NO_PICTURES);
  // Mirrors `pictures` synchronously so two picks/drops before a render each see the other's files.
  const held = useRef<Picture[]>(pictures);
  const [refusal, setRefusal] = useState<{ id: MessageId; name: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const [editing, setEditing] = useState(false);
  const [focused, setFocused] = useState(false);
  // Which of the "+" menu's mode and effort chips is open below the bar.
  const [settings, setSettings] = useState<{ mode: boolean; effort: boolean }>({ mode: false, effort: false });
  const [highlight, setHighlight] = useState(0);
  // Escape closes the list for the text it was pressed on; typing opens it again.
  const [closedFor, setClosedFor] = useState<string | null>(null);
  const [terminalRefused, setTerminalRefused] = useState<Refused | null>(null);
  const query = closedFor === text ? null : paletteQuery(text);
  const rows = query === null ? [] : narrow(query);
  const sendsOnEnter = enterSends();
  const canSend = enabled && !busy && text.trim() !== "";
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

  // Read through a ref by the drop listener and the picker, so each sees the pictures held now.
  const attach = (files: PickedFile[]) => {
    if (files.length === 0) return;
    let next = held.current;
    let refused: { id: MessageId; name: string } | null = null;
    for (const f of files) {
      const a = admitPicture(next, f.name, f.bytes);
      if (a.ok) next = [...next, a.picture];
      else refused ??= { id: a.refusal, name: a.name };
    }
    held.current = next;
    setPictures(next);
    setRefusal(refused);
  };
  const drop = (i: number) => {
    held.current = held.current.filter((_, j) => j !== i);
    setPictures(held.current);
  };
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
        if (held.current === sent) held.current = NO_PICTURES;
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
  return (
    <View testID="composer" ref={dropZone} style={{ gap: spacing.xs }}>
      <View testID="composer-bar" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <OverflowMenu
          testID="composer-menu"
          icon="plus"
          label={t("composer.menu")}
          items={[
            { id: "composer-menu-attach", label: t("attach.action"), icon: "paperclip", disabled: idle, onPress: choosePicture },
            { id: "composer-menu-commands", label: t("composer.commands"), icon: "slash-forward", disabled: idle, onPress: slash },
            { id: "composer-menu-mode", label: t("composer.menuMode"), icon: "shield-check-outline", onPress: () => setSettings((v) => ({ ...v, mode: !v.mode })) },
            { id: "composer-menu-effort", label: t("composer.menuEffort"), icon: "speedometer", onPress: () => setSettings((v) => ({ ...v, effort: !v.effort })) },
            { id: "composer-menu-expand", label: t("editor.open"), icon: "arrow-expand", disabled: idle, onPress: () => setEditing(true) },
          ]}
        />
        <View testID="composer-pill" style={{ flex: 1, flexDirection: "row", alignItems: "center", minHeight: 48, borderRadius: shape.full, borderWidth: 1, borderColor: focused ? theme.colors.primary : theme.colors.outline, backgroundColor: theme.colors.surfaceVariant, paddingStart: spacing.md, paddingEnd: spacing.xs, gap: spacing.xs }}>
          <TextInput
            testID="composer-input"
            mode="flat"
            multiline
            dense
            underlineStyle={{ height: 0 }}
            style={{ flex: 1, backgroundColor: "transparent", alignSelf: "center" }}
            accessibilityLabel={t("composer.label")}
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
          <IconAction compact testID="composer-attach" icon="paperclip" label={t("attach.action")} onPress={choosePicture} disabled={idle} />
          <IconAction compact testID="composer-commands" icon="slash-forward" label={t("composer.commands")} onPress={slash} disabled={idle || text !== ""} />
          <IconAction compact testID="composer-expand" icon="arrow-expand" label={t("editor.open")} onPress={() => setEditing(true)} disabled={idle} />
        </View>
        <SplitSendButton options={[{ id: "send", label: t("composer.send") }]} onSend={send} label={t("composer.send")} optionsLabel={t("composer.sendOptions")} busy={busy} disabled={!canSend} />
      </View>
      {query !== null ? <CommandPalette rows={rows} highlighted={Math.min(highlight, Math.max(rows.length - 1, 0))} onPick={pick} /> : null}
      {pictures.length > 0 ? (
        <View testID="composer-pictures" style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
          {pictures.map((p, i) => (
            <Chip
              key={`${i}-${p.name}`}
              testID="composer-picture"
              compact
              onClose={() => drop(i)}
              closeIconAccessibilityLabel={t("attach.remove", { name: p.name })}
            >
              {p.name}
            </Chip>
          ))}
        </View>
      ) : null}
      {refusal ? (
        <View accessible accessibilityRole="alert">
          <Text testID="composer-attach-refused" variant="bodySmall">
            {t(refusal.id, { name: refusal.name })}
          </Text>
        </View>
      ) : null}
      {/* Always mounted, so a blur (a click on Send) does not shift the bar under the pointer. */}
      <View testID="composer-actions" style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm, minHeight: 32 }}>
          <ModelChip daemon={daemon} sessionId={sessionId} model={model} models={models} resolved={resolvedModel} provider={provider} enabled={enabled} />
          {settings.mode ? <ModeChip daemon={daemon} sessionId={sessionId} mode={permissionMode} autoUnavailable={autoUnavailable ?? false} enabled={enabled} /> : null}
          {settings.effort ? <EffortChip daemon={daemon} sessionId={sessionId} effort={effort} enabled={enabled} /> : null}
          <View style={{ flex: 1 }} />
          {sendsOnEnter && focused ? (
            <Text testID="composer-hint" variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
              {t("composer.hint", { key: isMac() ? "Option" : "Alt" })}
            </Text>
          ) : null}
          {connected ? null : <Text variant="bodySmall">{t("composer.disconnected")}</Text>}
        </View>
      {autoUnavailable ? (
        <View accessible accessibilityRole="alert">
          <Text testID="mode-auto-unavailable" variant="bodySmall">
            {t("mode.autoUnavailable")}
          </Text>
        </View>
      ) : null}
      {terminalRefused ? (
        <View accessible accessibilityRole="alert">
          <Text variant="bodySmall">{t("commands.refused", { name: terminalRefused.name, why: t(terminalRefused.why) })}</Text>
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
          <Text variant="bodySmall">{t("composer.failed")}</Text>
          <Text variant="bodySmall">{t(failure)}</Text>
        </View>
      ) : null}
    </View>
  );
}
