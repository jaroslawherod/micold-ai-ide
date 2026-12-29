// The route of the page Token use (#3141, contracts/ui.md): `/token-use?of=task|session&id=<id>&sort=…`,
// its own address, so a reload keeps it and Back leaves it. Like Settings it fills the window, with one
// bar of its own. A project's and a coordinator's come with M2.
import React, { useCallback } from "react";
import { useLocalSearchParams, useRouter } from "expo-router";
import type { TokenSubject } from "@micold/protocol";
import { windowDesk } from "../../src/features/coordination/desk/address";
import { QuestionNotifier } from "../../src/features/coordination/QuestionNotifier";
import { SnapshotProvider } from "../../src/features/platform/sidebar/SnapshotProvider";
import { TokenUsePage } from "../../src/features/sessions/tokenUse/TokenUsePage";
import { useTitle } from "../../src/i18n/useTitle";

export default function TokenUse() {
  return (
    <SnapshotProvider>
      <TokenUseRoute />
    </SnapshotProvider>
  );
}

function TokenUseRoute() {
  useTitle("tokenUse.title");
  const router = useRouter();
  const { of, id, sort } = useLocalSearchParams<{ of?: string; id?: string; sort?: string }>();
  const onBack = useCallback(() => {
    if (router.canGoBack()) router.back();
    else router.replace(windowDesk() as never);
  }, [router]);
  const onSort = useCallback((next: string) => router.setParams({ sort: next }), [router]);
  const onOpen = useCallback((next: TokenSubject) => router.push({ pathname: "/token-use", params: { of: next.kind, id: next.id } } as never), [router]);
  const subject: TokenSubject = { kind: of === "session" ? "session" : "task", id: id ?? "" };
  return (
    <>
      <QuestionNotifier />
      <TokenUsePage key={`${subject.kind}/${subject.id}`} subject={subject} sort={sort ?? "total"} onSort={onSort} onBack={onBack} onOpen={onOpen} />
    </>
  );
}
