// Follows one location's setup run while the component is mounted (#2061 M6a2): opens the follow,
// holds what it delivers, and opens it again when the connection returns after a drop or a refusal.
import { useEffect, useState } from "react";
import type { LocationRef } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { initialSetup, onSetupEvent, type SetupView } from "./run";

export function useSetupRun(where: LocationRef): SetupView {
  const { orchestrator } = useApi();
  const [view, setView] = useState<SetupView>(initialSetup);
  const { daemon, project, location } = where;
  useEffect(() => {
    let current = initialSetup();
    let handle: ReturnType<typeof orchestrator.openSetup> | null = null;
    let off: (() => void) | null = null;
    const apply = (next: SetupView) => {
      current = next;
      setView(next);
    };
    const open = () => {
      off?.();
      handle?.close();
      const h = orchestrator.openSetup({ daemon, project, location });
      handle = h;
      off = h.onEvent((event) => {
        if (handle !== h) return;
        apply(onSetupEvent(current, event));
        // The daemon's relay ended while the socket stayed up (no connection change follows).
        if (
          event.type === "disconnected" &&
          orchestrator.connection.get().kind === "connected"
        )
          queueMicrotask(() => {
            if (handle === h) open();
          });
      });
    };
    apply(initialSetup());
    open();
    const offConnection = orchestrator.connection.subscribe((c) => {
      if (
        c.kind !== "connected" ||
        (current.connection !== "disconnected" &&
          current.connection !== "refused")
      )
        return;
      apply({ ...current, connection: "opening", refused: null });
      open();
    });
    return () => {
      offConnection();
      off?.();
      handle?.close();
      handle = null;
    };
  }, [orchestrator, daemon, project, location]);
  return view;
}
