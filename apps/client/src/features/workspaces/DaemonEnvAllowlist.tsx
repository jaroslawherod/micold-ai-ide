// A daemon's own default environment allowlist (#2175, FR-045): the names its sessions and setup
// scripts get in every project, `session.env_allowlist` of its configuration file. The daemon writes
// its own file; a daemon with no file, or a container or pod daemon, shows the list read only. Names
// only; the daemon's refusal of a reserved name is shown in the client's own words.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { DaemonEnvAllowlist as State, DaemonId } from "@micold/protocol";
import { AppText } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useRequest } from "../../platform/api/useRequest";
import { EnvAllowlistEditor } from "./EnvAllowlistEditor";

export function DaemonEnvAllowlist({ daemon, name }: { daemon: DaemonId; name: string }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [state, setState] = useState<State | undefined>();
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const { busy, failure, run, clear } = useRequest();
  useEffect(() => {
    let current = true;
    setState(undefined);
    setLoadFailure(null);
    orchestrator.getDaemonEnvAllowlist(daemon).then(
      (s) => current && setState(s),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  return (
    <View testID={`daemon-env-allowlist-${daemon}`} style={{ gap: spacing.xs }}>
      {loadFailure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.daemons.envAllowlist.loadFailed", { reason: t(loadFailure) })}
        </AppText>
      ) : null}
      {state?.editable ? (
        <EnvAllowlistEditor
          project={name}
          title="settings.daemons.envAllowlist.title"
          hint="settings.daemons.envAllowlist.hint"
          names={state.names}
          busy={busy}
          onSave={(names, after) => {
            clear();
            run(
              () => orchestrator.setDaemonEnvAllowlist(daemon, names),
              (saved) => {
                setState(saved);
                after();
              },
            );
          }}
        />
      ) : null}
      {state && !state.editable ? (
        <>
          <AppText role="bodyStrong">{t("settings.daemons.envAllowlist.title")}</AppText>
          <AppText role="caption" tone="muted">{t("settings.daemons.envAllowlist.readOnly")}</AppText>
          <AppText role="caption" tone="muted">{state.names.length ? state.names.join(", ") : t("settings.orchestratorProjects.none")}</AppText>
        </>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.saveFailed", { reason: t(failure) })}
        </AppText>
      ) : null}
    </View>
  );
}
