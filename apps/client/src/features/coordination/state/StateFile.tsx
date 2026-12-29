// One file of a coordinator's state area (#3160 US1, US2): read, and for the files the user may write, edited.
// A save names the version the text was made from; a refused one keeps the draft and says so.
import React, { useCallback, useState } from "react";
import { ScrollView, View } from "react-native";
import { useApi } from "../../../platform/api/ApiProvider";
import { useMayChange } from "../../../platform/api/useMayChange";
import { useRead } from "../../../platform/api/useRead";
import { useRequest } from "../../../platform/api/useRequest";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppText, AppTextField, EmptyState, ReadNote } from "../../../ui";
import { ConflictNotice } from "./ConflictNotice";
import { useDraft } from "./useDraft";

export function StateFile({ coordinator, path }: { coordinator: string; path: string }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const read = useRead(useCallback(() => orchestrator.readStateFile(coordinator, path), [orchestrator, coordinator, path]));
  const [draft, setDraft] = useDraft(`${coordinator}\n${path}`);
  const [conflict, setConflict] = useState<{ version?: string | undefined } | null>(null);
  const { busy, failure, run } = useRequest();
  const file = read.value;
  const writable = !!file?.editable && mayChange && file.content !== undefined;
  const changed = draft !== undefined && draft.text !== file?.content;
  const save = (base: string | undefined, text: string) =>
    run(
      () => orchestrator.writeStateFile(coordinator, path, text, base),
      (outcome) => {
        if (outcome.outcome === "conflict") {
          setConflict({ version: outcome.version ?? undefined });
          return;
        }
        setConflict(null);
        setDraft(undefined);
        read.set({ content: text, version: outcome.version, editable: true });
      },
    );
  const reload = () => {
    setConflict(null);
    setDraft(undefined);
    read.reload();
  };
  return (
    <ScrollView testID="state-file" style={{ flex: 1, minHeight: 0 }} contentContainerStyle={{ gap: spacing.sm, padding: spacing.md }}>
      <ReadNote read={read} name={path} testID="state-file" onRetry={read.reload} />
      {failure ? <AppBanner tone="error" testID="state-save-failed" text={t("settings.saveFailed", { reason: t(failure) })} /> : null}
      {conflict ? <ConflictNotice testID="state-conflict" text={t("state.conflict.file", { path })} onReload={reload} onOverwrite={draft ? () => save(conflict.version, draft.text) : undefined} /> : null}
      {file && file.content === undefined ? <EmptyState testID="state-file-unshown" icon="file-alert-outline" title={t("state.unshown.title")} text={t("state.unshown.text")} /> : null}
      {file && file.content !== undefined ? (
        <>
          {file.editable ? null : (
            <AppText role="caption" tone="muted" testID="state-file-read-only">
              {t("state.readOnlyFile")}
            </AppText>
          )}
          <AppTextField
            multiline
            mono
            label={path}
            testID="state-file-text"
            value={draft?.text ?? file.content}
            readOnly={!writable}
            disabled={busy}
            autoCapitalize="none"
            onChangeText={(text) => setDraft({ text, base: draft ? draft.base : file.version })}
          />
          {writable ? (
            <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
              <AppButton
                label={t("common.cancel")}
                testID="state-cancel"
                disabled={busy || draft === undefined}
                onPress={() => {
                  setConflict(null);
                  setDraft(undefined);
                }}
              />
              <AppButton label={t("settings.save")} emphasis="primary" testID="state-save" disabled={busy || !changed} onPress={() => save(draft!.base, draft!.text)} />
            </View>
          ) : null}
        </>
      ) : null}
    </ScrollView>
  );
}
