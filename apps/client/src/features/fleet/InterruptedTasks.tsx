// A daemon's interrupted tasks (#2126 M9, FR-023): a daemon outside local mode keeps nothing between
// runs, so when it restarts the tasks it held are gone. Each is listed with a Restart button that
// has the orchestrator send the order again with a fresh token. The sessions the task held are not
// resumed (the daemon keeps no record of them): the person starts them again.
import React, { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { DaemonId, InterruptedTaskEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

export function InterruptedTasks({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [tasks, setTasks] = useState<InterruptedTaskEntry[]>([]);
  const [restarted, setRestarted] = useState(false);
  const [failed, setFailed] = useState<MessageId | undefined>();
  useEffect(() => {
    let current = true;
    orchestrator.listInterruptedTasks().then(
      (rows) => current && setTasks(rows.filter((r) => r.daemon === daemon)),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  const restart = useCallback(
    async (task: InterruptedTaskEntry) => {
      setFailed(undefined);
      try {
        await orchestrator.restartTask(daemon, task.task);
        setTasks((rows) => rows.filter((r) => r.task !== task.task));
        setRestarted(true);
      } catch (err) {
        setFailed(errorKeyOf(err));
      }
    },
    [orchestrator, daemon],
  );
  if (tasks.length === 0 && !restarted) return null;
  return (
    <View testID={`settings-interrupted-${daemon}`} accessibilityRole="alert" style={{ gap: spacing.xs }}>
      {tasks.length > 0 ? (
        <>
          <Text variant="titleSmall">{t("settings.interrupted.title")}</Text>
          <Text variant="bodySmall">{t("settings.interrupted.explain")}</Text>
        </>
      ) : null}
      {tasks.map((task) => (
        <View key={task.task} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <Text variant="bodyMedium" style={{ flex: 1 }}>
            {t("settings.interrupted.row", { project: task.project, dir: task.dir || "—" })}
          </Text>
          <Button compact mode="outlined" onPress={() => void restart(task)} accessibilityLabel={t("settings.interrupted.restart")}>
            {t("settings.interrupted.restart")}
          </Button>
        </View>
      ))}
      {restarted ? <Text variant="bodySmall">{t("settings.interrupted.restarted")}</Text> : null}
      {failed ? <Text variant="bodySmall">{t(failed)}</Text> : null}
    </View>
  );
}
