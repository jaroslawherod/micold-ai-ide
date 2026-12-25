// A coordinator's page route (#2778 US1, US2): `/coordinator?id=<id>`, its own address so a reload
// and the browser's Back keep it. Its back control returns to where it was opened from, or home.
import React, { useCallback } from "react";
import { useLocalSearchParams, useRouter } from "expo-router";
import { CoordinatorPage } from "../../src/features/coordination/CoordinatorPage";
import { SnapshotProvider } from "../../src/features/platform/sidebar/SnapshotProvider";
import { useTitle } from "../../src/i18n/useTitle";

export default function Coordinator() {
  useTitle("coordinator.section.title");
  const router = useRouter();
  const { id } = useLocalSearchParams<{ id?: string }>();
  const onBack = useCallback(() => {
    if (router.canGoBack()) router.back();
    else router.replace("/" as never);
  }, [router]);
  return (
    <SnapshotProvider>
      <CoordinatorPage id={id ?? ""} onBack={onBack} />
    </SnapshotProvider>
  );
}
