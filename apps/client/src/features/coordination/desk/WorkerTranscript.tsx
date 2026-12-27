// A worker's own session in the desk's centre, with a way back to its coordinator (#2989 US2 s5).
import React from "react";
import { View } from "react-native";
import type { ChildRow, SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppText, CutText } from "../../../ui";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { SessionContent } from "../../sessions/SessionContent";
import { workerTitle } from "./derive";

export function WorkerTranscript({ worker, coordinator, onBack }: { worker: ChildRow; coordinator: string; onBack(): void }) {
  const t = useT();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const title = workerTitle(worker, tasks, projects);
  return (
    <View testID="child-transcript" role="region" accessibilityLabel={t("child.transcript", { project: title })} style={{ gap: spacing.sm, flex: 1, minHeight: 0, paddingHorizontal: spacing.md, paddingVertical: spacing.sm }}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <AppButton icon="arrow-left" testID="child-back" label={t("child.backTo", { name: coordinator })} onPress={onBack} />
        <View style={{ flexShrink: 1, minWidth: 0 }}>
          <CutText role="bodyStrong">{title}</CutText>
        </View>
      </View>
      {worker.session ? <SessionContent sessionId={worker.session as SessionId} /> : <AppText tone="muted">{t("child.noSession")}</AppText>}
    </View>
  );
}
