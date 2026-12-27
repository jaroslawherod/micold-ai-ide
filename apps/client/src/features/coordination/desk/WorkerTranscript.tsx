// A worker's own session in the desk's centre (#2989 US2 s5). The top bar names it and holds the way back
// to its coordinator (3069 FR-005).
import React from "react";
import { View } from "react-native";
import type { ChildRow, SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionContent } from "../../sessions/SessionContent";
import { workerTitle } from "./derive";

export function WorkerTranscript({ worker }: { worker: ChildRow }) {
  const t = useT();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const title = workerTitle(worker, tasks, projects);
  return (
    <View testID="child-transcript" role="region" accessibilityLabel={t("child.transcript", { project: title })} style={{ gap: spacing.sm, flex: 1, minHeight: 0, paddingHorizontal: spacing.md, paddingVertical: spacing.sm }}>
      {worker.session ? <SessionContent sessionId={worker.session as SessionId} inDesk /> : <AppText tone="muted">{t("child.noSession")}</AppText>}
    </View>
  );
}
