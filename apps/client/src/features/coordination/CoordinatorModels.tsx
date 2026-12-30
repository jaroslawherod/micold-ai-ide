// What a coordinator's session runs on (#2811 FR-008, #2992 FR-013), as a line of text for the top bar's
// details panel. A running session shows what it runs on; with none running, what the next start uses, with
// the Settings default named behind "Default".
import type { CoordinatorView } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { choiceLabel, effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";
import { shownChoice } from "./child";

export function useModelLine(c: CoordinatorView): string {
  const t = useT();
  const listed = useSnapshot((s) => (c.runtime.state === "running" ? s.snapshot?.sessions.find((x) => x.id === c.runtime.session) : undefined));
  // The runtime of a coordinator with no pod of its own stays "running" when its session ends.
  const running = c.runtime.state === "running" && listed?.state !== "stopped";
  const session = running ? listed : undefined;
  const defaults = useSnapshot((s) => s.snapshot?.defaultModels);
  const own = shownChoice(session, running ? undefined : c.choices);
  const model = running ? modelLabel(t, own.model) : choiceLabel(t, own.model, defaults?.coordinator);
  return t("coordinator.page.choices", { model, effort: effortLabel(t, own.effort) });
}
