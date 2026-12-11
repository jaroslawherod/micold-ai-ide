// The prompt box under a transcript (#2061 T052): Enter sends, Alt+Enter or Shift+Enter makes a new line,
// Ctrl+Enter or Cmd+Enter sends too (#2208). On a touch-only device and on native Enter makes a new line and
// Send sends (platform/composerKeys). Nothing is sent while disconnected (FR-009); a refused prompt keeps
// its text and says so.
// Pictures are picked or dropped (#2061 T060), checked against the daemon's limits, and sent with it.
// One bar (#2296 FR-005): a round "+" menu (attach, slash commands, mode, effort, expand), a pill field with
// quiet icon buttons, and a split Send. The mode and effort chips open from the menu into a row below the bar;
// the hint naming the keys shows only while the field is focused (2174 FR-028).
import React, { useEffect, useMemo, useRef, useState } from "react";
import { View, type TextInputKeyPressEvent } from "react-native";
import { Chip, Text, TextInput, useTheme } from "react-native-paper";
import type { DaemonId, PermissionMode, SessionCommand, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { shape, spacing } from "../../theme/tokens.generated";
import { ChoiceChip } from "../../components/ChoiceChip";
import { IconAction } from "../../components/IconAction";
import { OverflowMenu } from "../../components/OverflowMenu";
import { SplitSendButton } from "../../components/SplitSendButton";
import { enterSends } from "../../platform/composerKeys";
import { isMac } from "../../platform/keyboard";
import { errorKeyOf } from "../session/errors";
import { BypassConfirmDialog } from "../session/BypassConfirmDialog";
import { modeChoice, PERMISSION_MODES, ROW_DEFAULT_MODE } from "../session/permissionModes";
import { onFileDrop, pickFiles as browserPick, type PickedFile } from "../../platform/files";
import { admitPicture, promptImages, type Picture } from "./attachments";
import { commandKey, menuCommands, narrow, paletteQuery, terminalOnlyOf, type SlashCommand } from "./commands";
import { CommandPalette } from "./CommandPalette";
import { LargeEditor } from "./LargeEditor";

/** On the web the key event carries its modifiers. */
type KeyPress = TextInputKeyPressEvent & {
  nativeEvent: { ctrlKey?: boolean; metaKey?: boolean; altKey?: boolean; shiftKey?: boolean; isComposing?: boolean; keyCode?: number };
  preventDefault?(): void;
};

/** A terminal-only command that was typed to be sent: not sent, and why. */
type Refused = { name: string; why: MessageId };

/** Claude Code's levels, least to most (micold_core::structured::effort::EFFORT_LEVELS). */
export const EFFORT_LEVELS = ["low", "medium", "high", "xhigh", "max"] as const;

const DEFAULT_EFFORT = "default";

const EFFORT_LABEL: Record<(typeof EFFORT_LEVELS)[number] | typeof DEFAULT_EFFORT, MessageId> = {
  default: "effort.default",
  low: "effort.low",
  medium: "effort.medium",
  high: "effort.high",
  xhigh: "effort.xhigh",
  max: "effort.max",
};

/** One chip's request to the orchestrator: busy while it runs, and the reason a refusal gave (cleared by the
 * next request or by `clear`). */
function useChipRequest() {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const run = (request: () => Promise<void>) => {
    setBusy(true);
    setFailure(null);
    request().then(
      () => setBusy(false),
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };
  return { busy, failure, run, clear: () => setFailure(null) };
}

/** A refused chip change: what was not changed, then why. */
function ChipFailure({ title, failure }: { title: MessageId; failure: MessageId | null }) {
  const t = useT();
  if (!failure) return null;
  return (
    <View accessible accessibilityRole="alert">
      <Text variant="bodySmall">{t(title)}</Text>
      <Text variant="bodySmall">{t(failure)}</Text>
    </View>
  );
}

/** A structured session's reasoning effort (#2061 T057, FR-030) as a chip: the agent's default or one
 * of Claude Code's levels. The chip names the session row's choice; a refused change says so. */
function EffortChip({ daemon, sessionId, effort, enabled }: { daemon: DaemonId; sessionId: SessionId; effort: string | undefined; enabled: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useChipRequest();
  const current = effort ?? DEFAULT_EFFORT;
  const choose = (value: string) => {
    if (busy) return;
    run(() => orchestrator.setEffort({ daemon, session: sessionId }, value === DEFAULT_EFFORT ? null : value));
  };
  // A level a later CLI reports, outside the known list, is shown by its own name.
  const known: readonly string[] = [DEFAULT_EFFORT, ...EFFORT_LEVELS];
  const values = known.includes(current) ? known : [...known, current];
  const label = (v: string) => (Object.hasOwn(EFFORT_LABEL, v) ? t(EFFORT_LABEL[v as keyof typeof EFFORT_LABEL]) : v);
  return (
    <>
      <ChoiceChip testID="effort-chip" label={t("effort.current", { level: label(current) })} value={current} options={values.map((v) => ({ value: v, label: label(v) }))} onChange={choose} disabled={!enabled || busy} />
      <ChipFailure title="effort.failed" failure={failure} />
    </>
  );
}

/** A structured session's permission mode (#2206 FR-013) as a chip beside the effort chip: the mode it
 * is in, changed at any time; Bypass only after its confirmation. A refused change says so and the
 * chip keeps showing the session row's mode. While the Auto-unavailable notice shows, picking the mode
 * it already has is sent again: the daemon clears the notice on a mode request, not on a changed value. */
function ModeChip({ daemon, sessionId, mode, autoUnavailable, enabled }: { daemon: DaemonId; sessionId: SessionId; mode: PermissionMode | undefined; autoUnavailable: boolean; enabled: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useChipRequest();
  const [confirming, setConfirming] = useState(false);
  const current = mode ?? ROW_DEFAULT_MODE;
  // A failure belongs to the mode it was shown for: a change from elsewhere drops it.
  useEffect(clear, [mode]);
  const send = (value: PermissionMode) => run(() => orchestrator.setPermissionMode({ daemon, session: sessionId }, value));
  const choose = (value: string) => {
    if (busy) return;
    const picked = PERMISSION_MODES.find((m) => m.value === value);
    if (!picked) return;
    if (picked.bypass) setConfirming(true);
    else send(picked.value);
  };
  return (
    <>
      <ChoiceChip
        testID="mode-chip"
        label={t("mode.current", { mode: t(modeChoice(current).label) })}
        value={current}
        options={PERMISSION_MODES.map((m) => ({ value: m.value, label: t(m.label) }))}
        onChange={choose}
        repick={autoUnavailable}
        disabled={!enabled || busy}
      />
      {confirming ? (
        <BypassConfirmDialog
          onConfirm={() => {
            setConfirming(false);
            send("bypass");
          }}
          onCancel={() => setConfirming(false)}
        />
      ) : null}
      <ChipFailure title="mode.failed" failure={failure} />
    </>
  );
}

export interface ComposerProps {
  daemon: DaemonId;
  sessionId: SessionId;
  /** The session row's effort level; absent is the agent's default (#2061 T057). */
  effort?: string | undefined;
  /** The session row's permission mode; absent is Default (#2206 FR-013). */
  permissionMode?: PermissionMode | undefined;
  /** The CLI fell back from Auto to Default when it launched (#2206 FR-009): the notice says so. */
  autoUnavailable?: boolean | undefined;
  /** False while sending is not possible (disconnected, or the transcript ended). */
  enabled: boolean;
  connected: boolean;
  /** The file picker; the browser's by default. */
  pickFiles?: () => Promise<PickedFile[]>;
  /** Called when a prompt is sent, before the orchestrator answers. */
  onSend?: () => void;
  /** The session's own command list (#2351); null or absent while it has reported none: the fixed list. */
  commands?: readonly SessionCommand[] | null | undefined;
}

export function Composer({ daemon, sessionId, effort, permissionMode, autoUnavailable, enabled, connected, pickFiles = browserPick, onSend, commands = null }: ComposerProps) {
  const t = useT();
  const theme = useTheme();
  const { orchestrator } = useApi();
  const [text, setText] = useState("");
  const [pictures, setPictures] = useState<Picture[]>([]);
  // Mirrors `pictures` synchronously so two picks/drops before a render each see the other's files.
  const held = useRef<Picture[]>([]);
  const [refusal, setRefusal] = useState<{ id: MessageId; name: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const [editing, setEditing] = useState(false);
  const [focused, setFocused] = useState(false);
  // Which of the "+" menu's mode and effort chips is open below the bar.
  const [settings, setSettings] = useState<{ mode: boolean; effort: boolean }>({ mode: false, effort: false });
  // The highlighted row, by `commandKey`: a list that changes under the menu keeps it where it still is.
  const [highlight, setHighlight] = useState<string | null>(null);
  // Escape closes the list for the text it was pressed on; typing opens it again.
  const [closedFor, setClosedFor] = useState<string | null>(null);
  const [terminalRefused, setTerminalRefused] = useState<Refused | null>(null);
  const query = closedFor === text ? null : paletteQuery(text);
  const menu = useMemo(() => menuCommands(commands), [commands]);
  const rows = query === null ? [] : narrow(menu, query);
  const highlighted = Math.max(0, rows.findIndex((r) => commandKey(r) === highlight));
  const sendsOnEnter = enterSends();
  const canSend = enabled && !busy && text.trim() !== "";
  // The caret, so Alt+Enter can add a line where it is; unknown until the field reports it.
  const [selection, setSelection] = useState<{ start: number; end: number } | null>(null);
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
    setText(next);
    setHighlight(null);
    setTerminalRefused(null);
  };
  const pick = (c: SlashCommand) => {
    if (c.terminalOnly) {
      setTerminalRefused({ name: c.name, why: c.terminalOnly });
      return;
    }
    edit(`/${c.name} `);
    setSelection(null);
  };

  const send = () => {
    if (!canSend) return;
    const prompt = text;
    const terminal = terminalOnlyOf(menu, prompt);
    if (terminal?.terminalOnly) {
      setTerminalRefused({ name: terminal.name, why: terminal.terminalOnly });
      return;
    }
    const sent = pictures;
    setBusy(true);
    setFailure(null);
    onSend?.();
    orchestrator.sendPrompt({ daemon, session: sessionId }, prompt, promptImages(sent)).then(
      () => {
        setBusy(false);
        setText((now) => (now === prompt ? "" : now));
        setSelection(null);
        if (held.current === sent) held.current = [];
        setPictures((now) => (now === sent ? [] : now));
        setRefusal(null);
      },
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };

  /** A new line at the caret, replacing any selection (Alt+Enter: a browser adds none of its own). */
  const insertNewline = () => {
    const start = Math.min(selection?.start ?? text.length, text.length);
    const end = Math.min(selection?.end ?? text.length, text.length);
    edit(`${text.slice(0, start)}\n${text.slice(end)}`);
    setSelection({ start: start + 1, end: start + 1 });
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
            onSelectionChange={(e) => setSelection(e.nativeEvent.selection)}
            {...(selection ? { selection } : {})}
          />
          <IconAction compact testID="composer-attach" icon="paperclip" label={t("attach.action")} onPress={choosePicture} disabled={idle} />
          <IconAction compact testID="composer-commands" icon="slash-forward" label={t("composer.commands")} onPress={slash} disabled={idle || text !== ""} />
          <IconAction compact testID="composer-expand" icon="arrow-expand" label={t("editor.open")} onPress={() => setEditing(true)} disabled={idle} />
        </View>
        <SplitSendButton options={[{ id: "send", label: t("composer.send") }]} onSend={send} label={t("composer.send")} optionsLabel={t("composer.sendOptions")} busy={busy} disabled={!canSend} />
      </View>
      {query !== null ? <CommandPalette rows={rows} highlighted={highlighted} onPick={pick} /> : null}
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
            setSelection(null);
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
