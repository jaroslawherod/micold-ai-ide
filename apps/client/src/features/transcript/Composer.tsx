// The prompt box under a transcript (#2061 T052): Ctrl+Enter or Cmd+Enter sends, Enter alone makes a
// new line. Nothing is sent while disconnected (FR-009); a refused prompt keeps its text and says so.
// Pictures are picked or dropped (#2061 T060), checked against the daemon's limits, and sent with it.
import React, { useEffect, useRef, useState } from "react";
import { View, type TextInputKeyPressEvent } from "react-native";
import { Button, Chip, Text, TextInput } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";
import { onFileDrop, pickFiles as browserPick, type PickedFile } from "../../platform/files";
import { admitPicture, promptImages, type Picture } from "./attachments";
import { narrow, paletteQuery, terminalOnlyOf, type SlashCommand } from "./commands";
import { CommandPalette } from "./CommandPalette";
import { LargeEditor } from "./LargeEditor";

/** On the web the key event carries its modifiers. */
type KeyPress = TextInputKeyPressEvent & { nativeEvent: { ctrlKey?: boolean; metaKey?: boolean }; preventDefault?(): void };

/** A terminal-only command that was typed to be sent: not sent, and why. */
type Refused = { name: string; why: MessageId };

export interface ComposerProps {
  daemon: DaemonId;
  sessionId: SessionId;
  /** False while sending is not possible (disconnected, or the transcript ended). */
  enabled: boolean;
  connected: boolean;
  /** The file picker; the browser's by default. */
  pickFiles?: () => Promise<PickedFile[]>;
}

export function Composer({ daemon, sessionId, enabled, connected, pickFiles = browserPick }: ComposerProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [text, setText] = useState("");
  const [pictures, setPictures] = useState<Picture[]>([]);
  // Mirrors `pictures` synchronously so two picks/drops before a render each see the other's files.
  const held = useRef<Picture[]>([]);
  const [refusal, setRefusal] = useState<{ id: MessageId; name: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const [editing, setEditing] = useState(false);
  const [highlight, setHighlight] = useState(0);
  // Escape closes the list for the text it was pressed on; typing opens it again.
  const [closedFor, setClosedFor] = useState<string | null>(null);
  const [terminalRefused, setTerminalRefused] = useState<Refused | null>(null);
  const query = closedFor === text ? null : paletteQuery(text);
  const rows = query === null ? [] : narrow(query);
  const canSend = enabled && !busy && text.trim() !== "";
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
    setHighlight(0);
    setTerminalRefused(null);
  };
  const pick = (c: SlashCommand) => {
    if (c.terminalOnly) {
      setTerminalRefused({ name: c.name, why: c.terminalOnly });
      return;
    }
    edit(`/${c.name} `);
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
    orchestrator.sendPrompt({ daemon, session: sessionId }, prompt, promptImages(sent)).then(
      () => {
        setBusy(false);
        setText((now) => (now === prompt ? "" : now));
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

  const onKeyPress = (e: KeyPress) => {
    const { key, ctrlKey, metaKey } = e.nativeEvent;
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
        if (key === "Enter" || key === "Tab") {
          stop();
          const row = rows[Math.min(highlight, rows.length - 1)];
          if (row) pick(row);
          return;
        }
      }
    }
    if (key !== "Enter" || !(ctrlKey || metaKey)) return;
    e.preventDefault?.();
    send();
  };

  return (
    <View testID="composer" ref={dropZone} style={{ gap: spacing.xs }}>
      <TextInput
        testID="composer-input"
        mode="outlined"
        multiline
        label={t("composer.label")}
        accessibilityLabel={t("composer.label")}
        placeholder={t("composer.placeholder")}
        value={text}
        onChangeText={edit}
        onKeyPress={onKeyPress}
      />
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
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Button testID="composer-attach" mode="outlined" onPress={() => void pickFiles().then((files) => attachRef.current(files))} disabled={!enabled || busy} accessibilityLabel={t("attach.action")}>
          {t("attach.action")}
        </Button>
        <Button testID="composer-expand" mode="outlined" onPress={() => setEditing(true)} disabled={!enabled || busy} accessibilityLabel={t("editor.open")}>
          {t("editor.open")}
        </Button>
        <Button testID="composer-send" mode="contained" onPress={send} disabled={!canSend} accessibilityLabel={t("composer.send")}>
          {t("composer.send")}
        </Button>
        {connected ? null : <Text variant="bodySmall">{t("composer.disconnected")}</Text>}
      </View>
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
