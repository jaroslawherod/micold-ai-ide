// Adding a project (#2061 US2 scenario 1, #2081 FR-001): a daemon that is online and a GitHub URL
// the daemon clones (the default), or a repository path on it. The orchestrator checks the URL or
// the path; a refusal is shown translated and the form stays open. With no daemon online it says why in the
// place of the form (#3074). The project reaches the sidebar through the feed.
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { AppTextField } from "../../ui/AppTextField";
import { useApi } from "../../platform/api/ApiProvider";
import { Choice } from "../../ui/Choice";
import { useT } from "../../i18n/IntlProvider";
import { onlineDaemons, useNoDaemon } from "../fleet/noDaemon";
import { NoDaemonNotice } from "../fleet/NoDaemonNotice";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { isStale } from "../platform/sidebar/store";
import { useRequest } from "../../platform/api/useRequest";

export function AddProjectDialog({ onDismiss, onAdded }: { onDismiss(): void; onAdded(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const daemons = useMemo(() => (snapshot ? onlineDaemons(snapshot).filter((d) => !isStale(d.status, connection)) : []), [snapshot, connection]);
  const noDaemon = useNoDaemon();
  const [picked, setPicked] = useState<string | undefined>(undefined);
  // The first daemon is checked by default, one that is not a coordinator's before one that is, and pinned like a
  // pick: a daemon that went offline is not swapped for another, since the path belongs to its machine.
  const first = (daemons.find((d) => !snapshot?.provisioned?.find((row) => row.id === d.id)?.role) ?? daemons[0])?.id;
  useEffect(() => {
    if (picked === undefined && first !== undefined) setPicked(first);
  }, [picked, first]);
  const daemon = daemons.find((d) => d.id === (picked ?? first));
  const [by, setBy] = useState<"url" | "path">("url");
  const [values, setValues] = useState({ url: "", path: "" });
  const value = values[by].trim();
  const { busy, failure, run } = useRequest();
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const add = () => {
    if (!daemon || busy || value === "") return;
    if (by === "url") run(() => orchestrator.addProjectByUrl(daemon.id, value), onAdded);
    else run(() => orchestrator.addProject(daemon.id, value), onAdded);
  };
  return (
    <AppDialog
      visible
      onDismiss={dismiss}
      busy={busy}
      title={t("project.add.title")}
      testID="add-project-dialog"
      actions={
        <>
          <AppButton testID="add-project-cancel" label={t("common.cancel")} onPress={dismiss} disabled={busy} />
          {noDaemon ? null : <AppButton label={t("project.add.confirm")} emphasis="primary" onPress={add} disabled={busy || !daemon || value === ""} />}
        </>
      }
    >
      {noDaemon ? (
        <NoDaemonNotice t={t} state={noDaemon} />
      ) : (
        <>
          {daemons.length > 0 && !daemon ? <AppText>{t("project.add.daemonGone")}</AppText> : null}
          {daemons.length > 1 || (daemons.length > 0 && !daemon) ? (
            <>
              <AppText role="label">{t("project.add.daemon")}</AppText>
              <View accessibilityRole="radiogroup">
                {daemons.map((d) => (
                  <Choice key={d.id} checked={d.id === daemon?.id} onPress={() => setPicked(d.id)} label={d.name} />
                ))}
              </View>
            </>
          ) : null}
          <View accessibilityRole="radiogroup">
            <Choice checked={by === "url"} onPress={() => setBy("url")} label={t("project.add.byUrl")} disabled={busy} />
            <Choice checked={by === "path"} onPress={() => setBy("path")} label={t("project.add.byPath")} disabled={busy} />
          </View>
          <AppTextField
            key={by}
            testID={`add-project-${by}`}
            label={t(by === "url" ? "project.add.url" : "project.add.path")}
            helper={t(by === "url" ? "project.add.urlHint" : "project.add.hint")}
            value={values[by]}
            onChangeText={(text) => setValues((v) => ({ ...v, [by]: text }))}
            onSubmitEditing={add}
            disabled={busy || !daemon}
            autoCapitalize="none"
            autoCorrect={false}
            autoFocus
          />
        </>
      )}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
