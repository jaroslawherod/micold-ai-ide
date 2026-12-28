// Settings > Coordinators (#2992 US1, US2): the default model of coordinators and of workers. A pick is
// stored at once; a chip shows the snapshot's value alone, so one that was not saved never shows.
import React from "react";
import { View } from "react-native";
import type { DefaultModelRole } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useRequest } from "../../platform/api/useRequest";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner } from "../../ui/AppBanner";
import { SettingsCard } from "../../ui/SettingsCard";
import { SnapshotNote } from "../platform/sidebar/SnapshotNote";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { ModelPicker } from "../sessions/transcript/SessionChoicePickers";

const ROLES: readonly (readonly [DefaultModelRole, MessageId])[] = [
  ["coordinator", "settings.defaultModels.coordinators"],
  ["worker", "settings.defaultModels.workers"],
];

export function DefaultModelsSettings() {
  const t = useT();
  const { orchestrator } = useApi();
  const loaded = useSnapshot((s) => s.snapshot !== null);
  const defaults = useSnapshot((s) => s.snapshot?.defaultModels);
  const { busy, failure, run } = useRequest();
  return (
    <>
      {failure ? <AppBanner tone="error" testID="default-models-failure" text={t("settings.defaultModels.failed", { reason: t(failure) })} /> : null}
      <SettingsCard testID="settings-default-models" title={t("settings.defaultModels.title")} description={t("settings.defaultModels.description")}>
        <SnapshotNote name={t("settings.defaultModels.title")} testID="settings-default-models" />
        {loaded ? (
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
            {ROLES.map(([role, label]) => (
              <ModelPicker
                key={role}
                t={t}
                testID={`default-model-${role}`}
                label={label}
                model={defaults?.[role]}
                onModel={(model) => run(() => orchestrator.setDefaultModel(role, model), () => {})}
                disabled={busy || !defaults}
              />
            ))}
          </View>
        ) : null}
      </SettingsCard>
    </>
  );
}
