// A project's default prompt (#2277 US4, FR-016 to FR-018): the text a new session in this project
// starts from, in place of the daemon-wide default prompt. Saved with the group's own button, cleared
// with its own; the limit is shown as a count beside the field and the orchestrator enforces it.
// A refusal names what was wrong with the text sent, as the daemon-wide field does.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { parsePromptTemplate, type RegistryProjectEntry } from "@micold/protocol";
import { AppButton, AppText, AppTextField } from "../../ui";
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
      <AppTextField multiline label={t("settings.project.prompt.label", { project: project.name })} value={text} onChangeText={(v) => {
          setDone(false);
          setText(v);
        }} disabled={busy} autoCapitalize="none" />
      <AppText role="caption" tone="muted" testID={`project-prompt-count-${project.identity}`} accessibilityRole={length > project.defaultPromptMax ? "alert" : undefined}>
        {t("settings.project.prompt.count", { count: length, max: project.defaultPromptMax })}
      </AppText>
      <AppText role="caption" tone="muted">{t("settings.template.help")}</AppText>
      <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
        <AppButton label={t("settings.project.prompt.clear", { project: project.name })} disabled={busy || stored === ""} onPress={() => submit(null)} />
        <AppButton label={t("settings.project.prompt.save", { project: project.name })} emphasis="tonal" disabled={busy} onPress={() => submit(text)} />
      </View>
      {done ? (
        <AppText role="caption" tone="muted" testID={`project-prompt-saved-${project.identity}`}>
          {t("settings.saved")}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID={`project-group-prompt-failure-${project.identity}`}>
          {t("settings.saveFailed", { reason })}
        </AppText>
      ) : null}
    </View>
  );
}
