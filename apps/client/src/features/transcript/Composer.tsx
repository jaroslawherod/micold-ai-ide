// The prompt box under a transcript (#2061 T052): Ctrl+Enter or Cmd+Enter sends, Enter alone makes a
// new line. Nothing is sent while disconnected (FR-009); a refused prompt keeps its text and says so.
import React, { useState } from "react";
import { View, type TextInputKeyPressEvent } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";

/** On the web the key event carries its modifiers. */
type KeyPress = TextInputKeyPressEvent & { nativeEvent: { ctrlKey?: boolean; metaKey?: boolean }; preventDefault?(): void };

export interface ComposerProps {
  daemon: DaemonId;
  sessionId: SessionId;
  /** False while sending is not possible (disconnected, or the transcript ended). */
  enabled: boolean;
  connected: boolean;
}

export function Composer({ daemon, sessionId, enabled, connected }: ComposerProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const canSend = enabled && !busy && text.trim() !== "";

  const send = () => {
    if (!canSend) return;
    const prompt = text;
    setBusy(true);
    setFailure(null);
    orchestrator.sendPrompt({ daemon, session: sessionId }, prompt).then(
      () => {
        setBusy(false);
        setText((now) => (now === prompt ? "" : now));
      },
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };

  const onKeyPress = (e: KeyPress) => {
    const { key, ctrlKey, metaKey } = e.nativeEvent;
    if (key !== "Enter" || !(ctrlKey || metaKey)) return;
    e.preventDefault?.();
    send();
  };

  return (
    <View testID="composer" style={{ gap: spacing.xs }}>
      <TextInput
        testID="composer-input"
        mode="outlined"
        multiline
        label={t("composer.label")}
        accessibilityLabel={t("composer.label")}
        placeholder={t("composer.placeholder")}
        value={text}
        onChangeText={setText}
        onKeyPress={onKeyPress}
      />
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Button testID="composer-send" mode="contained" onPress={send} disabled={!canSend} accessibilityLabel={t("composer.send")}>
          {t("composer.send")}
        </Button>
        {connected ? null : <Text variant="bodySmall">{t("composer.disconnected")}</Text>}
      </View>
      {failure ? (
        <View accessible accessibilityRole="alert">
          <Text variant="bodySmall">{t("composer.failed")}</Text>
          <Text variant="bodySmall">{t(failure)}</Text>
        </View>
      ) : null}
    </View>
  );
}
