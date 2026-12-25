// What a coordinator's session and its workers run on (#2811 FR-008, #2992 FR-013), one line each. A
// running session shows what it runs on; with none running, what the next start uses, with the
// Settings default named behind "Default". A component of its own, so the view can place it.
import React from "react";
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { AppText } from "../../ui/AppText";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { choiceLabel, DEFAULT_EFFORT, effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";
import { shownChoice } from "./child";

export function CoordinatorModels({ coordinator: c }: { coordinator: CoordinatorView }) {
  const t = useT();
  const running = c.runtime.state === "running";
  const session = useSnapshot((s) => (running ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  const defaults = useSnapshot((s) => s.snapshot?.defaultModels);
  const on = shownChoice(session);
  const own = running
    ? { model: modelLabel(t, on.model), effort: on.effort }
    : { model: choiceLabel(t, c.choices?.model, defaults?.coordinator), effort: c.choices?.effort };
  return (
    <>
      <AppText role="caption" tone="muted" testID="coordinator-choices">
        {t("coordinator.page.choices", { model: own.model, effort: effortLabel(t, own.effort ?? DEFAULT_EFFORT) })}
      </AppText>
      <AppText role="caption" tone="muted" testID="coordinator-worker-choices-shown">
        {t("coordinator.page.workerChoices", {
          model: choiceLabel(t, c.choices?.worker_model, defaults?.worker),
          effort: effortLabel(t, c.choices?.worker_effort ?? DEFAULT_EFFORT),
        })}
      </AppText>
    </>
  );
}
