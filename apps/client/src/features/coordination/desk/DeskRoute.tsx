// The desk as a page: under its own snapshot, with the window's title (#2989). `/` and `/coordinator` show it.
import React, { useEffect } from "react";
import { useTitle } from "../../../i18n/useTitle";
import { trail } from "../../platform/navigation/history";
import { SnapshotProvider } from "../../platform/sidebar/SnapshotProvider";
import { Desk } from "./Desk";

export function DeskRoute() {
  useTitle("coordinator.section.title");
  useEffect(() => trail.leave(), []);
  return (
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>
  );
}
