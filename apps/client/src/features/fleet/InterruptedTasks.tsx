// A daemon's interrupted tasks (#2126 M9, FR-023): a daemon outside local mode keeps nothing between
// runs, so when it restarts the tasks it held are gone. Each is listed with a Restart button that
// has the orchestrator send the order again with a fresh token. The sessions the task held are not
// resumed (the daemon keeps no record of them): the person starts them again.
import React, { useCallback, useState } from "react";
import { View } from "react-native";
import type { DaemonId, InterruptedTaskEntry } from "@micold/protocol";
import { AppButton, AppText, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { useRead } from "../../platform/api/useRead";

export function InterruptedTasks({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const read = useRead(useCallback(async () => (await orchestrator.listInterruptedTasks()).filter((r) => r.daemon === daemon), [orchestrator, daemon]));
  /** The tasks sent again from here. */
  const [sent, setSent] = useState<ReadonlySet<string>>(new Set());
  const tasks = (read.value ?? []).filter((r) => !sent.has(r.task));
  const restarted = sent.size > 0;
  const [failed, setFailed] = useState<MessageId | undefined>();
  const restart = useCallback(
    async (task: InterruptedTaskEntry) => {
      setFailed(undefined);
      try {
        await orchestrator.restartTask(daemon, task.task);
        setSent((all) => new Set([...all, task.task]));
      } catch (err) {
        setFailed(errorKeyOf(err));
      }
    },
    [orchestrator, daemon],
  );
  if (tasks.length === 0 && !restarted) return <ReadNote read={read} name={t("settings.interrupted.title")} testID={`settings-interrupted-${daemon}`} />;
  return (
    <View testID={`settings-interrupted-${daemon}`} accessibilityRole="alert" style={{ gap: spacing.xs }}>
      {tasks.length > 0 ? (
        <>
          <AppText role="bodyStrong">{t("settings.interrupted.title")}</AppText>
          <AppText role="caption" tone="muted">{t("settings.interrupted.explain")}</AppText>
        </>
      ) : null}
      {tasks.map((task) => (
        <View key={task.task} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <View style={{ flex: 1 }}>
            <AppText>
              {t("settings.interrupted.row", { project: task.project, dir: task.dir || "—" })}
            </AppText>
          </View>
          <AppButton label={t("settings.interrupted.restart")} emphasis="tonal" onPress={() => void restart(task)} />
        </View>
      ))}
      {restarted ? <AppText role="caption" tone="muted">{t("settings.interrupted.restarted")}</AppText> : null}
      {failed ? <AppText role="caption" tone="danger">{t(failed)}</AppText> : null}
    </View>
  );
}
