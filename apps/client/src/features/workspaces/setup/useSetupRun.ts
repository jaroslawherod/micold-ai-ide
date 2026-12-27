// Follows one location's setup run while the component is mounted (#2061 M6a2), through the follow
// every reader of that location shares (follows.ts, #2061 M6a2b).
import { useEffect, useState } from "react";
import type { LocationRef } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { followSetup } from "./follows";
import { initialSetup, type SetupView } from "./run";

export function useSetupRun(where: LocationRef): SetupView {
  const { orchestrator } = useApi();
  const [view, setView] = useState<SetupView>(initialSetup);
  const { daemon, project, location } = where;
  useEffect(() => followSetup(orchestrator, { daemon, project, location }, setView), [orchestrator, daemon, project, location]);
  return view;
}
