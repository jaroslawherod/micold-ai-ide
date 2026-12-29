// A project's implementation rules (#3160 US3): the user's binding text for every task of the project, saved
// with the group's own button. A save names the version it was made from, so another window's is not replaced
// unseen.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { useRead } from "../../platform/api/useRead";
import { useRequest } from "../../platform/api/useRequest";
import { useT } from "../../i18n/IntlProvider";
import { RULES_MAX_HEIGHT } from "../../theme/layout";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, AppButton, AppText, AppTextField, ReadNote } from "../../ui";
import { ConflictNotice } from "../coordination/state/ConflictNotice";
import { useDraft } from "../coordination/state/useDraft";

export function ImplementationRulesGroup({ project, name }: { project: string; name: string }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const read = useRead(useCallback(() => orchestrator.implementationRules(project), [orchestrator, project]));
  const [draft, setDraft] = useDraft(`rules\n${project}`);
  const [conflict, setConflict] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const { busy, failure, run } = useRequest();
  const rules = read.value;
  const changed = draft !== undefined && draft.text !== rules?.text;
  const save = (base: string, text: string) => {
    setDone(false);
    run(
      () => orchestrator.setImplementationRules(project, text, base),
      (answer) => {
        if (!answer.saved) {
          setConflict(answer.rules.version);
          return;
        }
        setConflict(null);
        setDraft(undefined);
        setDone(true);
        read.set(answer.rules);
      },
    );
  };
  const reload = () => {
    setConflict(null);
    setDraft(undefined);
    read.reload();
  };
  return (
    <View style={{ gap: spacing.sm }}>
      <ReadNote read={read} name={t("rules.title")} testID={`rules-${project}`} onRetry={read.reload} />
      {conflict !== null ? <ConflictNotice testID={`rules-conflict-${project}`} text={t("rules.conflict")} onReload={reload} onOverwrite={draft ? () => save(conflict, draft.text) : undefined} /> : null}
      {rules ? (
        <>
          <AppTextField
            multiline
            label={t("rules.label", { project: name })}
            testID={`rules-text-${project}`}
            maxHeight={RULES_MAX_HEIGHT}
            value={draft?.text ?? rules.text}
            readOnly={!mayChange}
            disabled={busy}
            onChangeText={(text) => {
              setDone(false);
              setDraft({ text, base: draft ? draft.base : rules.version });
            }}
          />
          {mayChange ? (
            <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
              <AppButton
                label={t("common.cancel")}
                testID={`rules-cancel-${project}`}
                disabled={busy || draft === undefined}
                onPress={() => {
                  setConflict(null);
                  setDraft(undefined);
                }}
              />
              <AppButton label={t("rules.save", { project: name })} emphasis="tonal" testID={`rules-save-${project}`} disabled={busy || !changed} onPress={() => save(draft!.base ?? rules.version, draft!.text)} />
            </View>
          ) : null}
        </>
      ) : null}
      {done ? (
        <AppText role="caption" tone="muted" testID={`rules-saved-${project}`}>
          {t("settings.saved")}
        </AppText>
      ) : null}
      {failure ? <AppBanner tone="error" testID={`rules-failed-${project}`} text={t("settings.saveFailed", { reason: t(failure) })} /> : null}
    </View>
  );
}
