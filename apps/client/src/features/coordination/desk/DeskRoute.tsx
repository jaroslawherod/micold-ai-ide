// The desk as a page: under its own snapshot, with the window's title (#2989). `/` and `/coordinator` show it.
import React from "react";
import { useTitle } from "../../../i18n/useTitle";
import { SnapshotProvider } from "../../platform/sidebar/SnapshotProvider";
import { Desk } from "./Desk";

export function DeskRoute() {
  useTitle("coordinator.section.title");
  return (
    <SnapshotProvider>
      <Desk />
    </SnapshotProvider>
  );
}
