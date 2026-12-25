// What a coordinator's session and its workers run on (#2811 FR-008, #2992 FR-013), side by side where
// both fit. A running session shows what it runs on; with none running, what the next start uses, with
// the Settings default named behind "Default".
import React from "react";
import { View } from "react-native";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui/AppText";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { choiceLabel, DEFAULT_EFFORT, effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";
import { shownChoice } from "./child";

export function CoordinatorModels({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const listed = useSnapshot((s) => (c.runtime.state === "running" ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  // The runtime of a coordinator with no pod of its own stays "running" when its session ends.
  const running = c.runtime.state === "running" && listed?.state !== "stopped";
  const session = running ? listed : undefined;
  const defaults = useSnapshot((s) => s.snapshot?.defaultModels);
  const own = shownChoice(session, running ? undefined : c.choices);
  const model = running ? modelLabel(t, own.model) : choiceLabel(t, own.model, defaults?.coordinator);
  return (
    <View style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.md }}>
      <AppText role="caption" tone="muted" testID="coordinator-choices">
        {t("coordinator.page.choices", { model, effort: effortLabel(t, own.effort) })}
      </AppText>
      <AppText role="caption" tone="muted" testID="coordinator-worker-choices-shown">
        {t("coordinator.page.workerChoices", {
          model: choiceLabel(t, c.choices?.worker_model, defaults?.worker),
          effort: effortLabel(t, c.choices?.worker_effort ?? DEFAULT_EFFORT),
        })}
      </AppText>
    </View>
  );
}
