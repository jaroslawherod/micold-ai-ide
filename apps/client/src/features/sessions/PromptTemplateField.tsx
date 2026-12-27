// A daemon's default prompt template (#2061 M6c, T238): the text a new worktree's first prompt
// starts from. Saved on Save as written; the field then shows what the daemon answered. A template
// that does not parse is refused by the orchestrator (1161 FR-005); the field names the unknown
// placeholder from the text it sent.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { parsePromptTemplate, type DaemonId, type DaemonSettings } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";

export function PromptTemplateField({ daemon, saved, onSaved }: { daemon: DaemonId; saved: string; onSaved: (s: DaemonSettings) => void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [text, setText] = useState(saved);
  const [done, setDone] = useState(false);
  const [sent, setSent] = useState(text);
  const { busy, failure, run } = useRequest();
  useEffect(() => setText(saved), [saved]);
  const save = () => {
    setDone(false);
    setSent(text);
    run(
      () => orchestrator.updateSettings(daemon, { defaultPromptTemplate: text }),
      (s) => {
        setDone(true);
        onSaved(s);
      },
    );
  };
  const parsed = failure === "refusal.unknownPlaceholder" ? parsePromptTemplate(sent) : null;
  const reason = parsed && !parsed.ok && parsed.problem.kind === "unknown" ? t("settings.template.unknownPlaceholder", { name: parsed.problem.name }) : failure ? t(failure) : "";
  return (
    <View style={{ gap: spacing.sm }}>
      <TextInput
        multiline
        dense
        label={t("settings.template.label")}
        accessibilityLabel={t("settings.template.label")}
        value={text}
        onChangeText={(v) => {
          setDone(false);
          setText(v);
        }}
        disabled={busy}
        autoCapitalize="none"
      />
      <Text testID="settings-template-help" variant="bodySmall">
        {t("settings.template.help")}
      </Text>
      <Button mode="outlined" compact disabled={busy} onPress={save} accessibilityLabel={t("settings.template.save")}>
        {t("settings.template.save")}
      </Button>
      {done ? (
        <Text testID="settings-template-saved" variant="bodySmall">
          {t("settings.saved")}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.saveFailed", { reason })}
        </Text>
      ) : null}
    </View>
  );
}
