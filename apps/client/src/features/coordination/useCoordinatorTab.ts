// The tab a coordinator's page shows, kept per coordinator in the browser (src/platform/storage.ts), so
// leaving the page and coming back reopens it (#2890). "Needs you" is at the side of the desk (#2989). A value that is not a tab reads as Chat.
import { useCallback, useState } from "react";
import { browserStorage, safeRead, safeWrite } from "../../platform/storage";

export const COORDINATOR_TABS = ["chat", "kanban", "children"] as const;
export type CoordinatorTab = (typeof COORDINATOR_TABS)[number];

export const coordinatorTabKey = (id: string) => `micold.coordinator.tab.${id}`;

const parse = (raw: string | undefined): CoordinatorTab => ((COORDINATOR_TABS as readonly string[]).includes(raw ?? "") ? (raw as CoordinatorTab) : "chat");

export function useCoordinatorTab(id: string): [CoordinatorTab, (tab: CoordinatorTab) => void] {
  const [tab, set] = useState<CoordinatorTab>(() => parse(safeRead(browserStorage(), coordinatorTabKey(id))));
  const select = useCallback(
    (next: CoordinatorTab) => {
      set(next);
      safeWrite(browserStorage(), coordinatorTabKey(id), next);
    },
    [id],
  );
  return [tab, select];
}
