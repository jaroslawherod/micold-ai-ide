// A project's default prompt (#2277 US4, FR-016 to FR-018): the text a new session in this project
// starts from, in place of the daemon-wide default prompt. Saved with the group's own button, cleared
// with its own; the limit is shown as a count beside the field and the orchestrator enforces it.
// A refusal names what was wrong with the text sent, as the daemon-wide field does.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { parsePromptTemplate, type RegistryProjectEntry } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useGroupSave } from "../workspaces/useGroupSave";

export function ProjectPromptGroup({ project, beginSave }: { project: RegistryProjectEntry; beginSave(): (list: RegistryProjectEntry[]) => void }) {
  const t = useT();
  const { busy, failure, save } = useGroupSave(project, beginSave);
  const stored = project.defaultPrompt ?? "";
  const [text, setText] = useState(stored);
  const [sent, setSent] = useState(stored);
  const [done, setDone] = useState(false);
  // What the orchestrator answered is what the field shows (FR-015): a reload or a clear follows it.
  useEffect(() => setText(stored), [stored]);
  const length = [...text].length;
  const submit = (next: string | null) => {
    setDone(false);
    setSent(next ?? "");
    save({ defaultPrompt: next }, () => setDone(true));
  };
  const parsed = failure === "refusal.unknownPlaceholder" ? parsePromptTemplate(sent) : null;
  const reason = parsed && !parsed.ok && parsed.problem.kind === "unknown" ? t("settings.template.unknownPlaceholder", { name: parsed.problem.name }) : failure ? t(failure) : "";
  return (
    <View style={{ gap: spacing.sm }}>
      <TextInput
        multiline
        dense
        label={t("settings.project.prompt.label", { project: project.name })}
        accessibilityLabel={t("settings.project.prompt.label", { project: project.name })}
        value={text}
        onChangeText={(v) => {
          setDone(false);
          setText(v);
        }}
        disabled={busy}
        autoCapitalize="none"
      />
      <Text testID={`project-prompt-count-${project.identity}`} variant="bodySmall" accessibilityRole={length > project.defaultPromptMax ? "alert" : undefined}>
        {t("settings.project.prompt.count", { count: length, max: project.defaultPromptMax })}
      </Text>
      <Text variant="bodySmall">{t("settings.template.help")}</Text>
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
        <Button mode="outlined" compact disabled={busy} onPress={() => submit(text)} accessibilityLabel={t("settings.project.prompt.save", { project: project.name })}>
          {t("settings.project.prompt.save", { project: project.name })}
        </Button>
        <Button compact disabled={busy || stored === ""} onPress={() => submit(null)} accessibilityLabel={t("settings.project.prompt.clear", { project: project.name })}>
          {t("settings.project.prompt.clear", { project: project.name })}
        </Button>
      </View>
      {done ? (
        <Text testID={`project-prompt-saved-${project.identity}`} variant="bodySmall">
          {t("settings.saved")}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`project-group-prompt-failure-${project.identity}`}>
          {t("settings.saveFailed", { reason })}
        </Text>
      ) : null}
    </View>
  );
}
