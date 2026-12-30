// The route of the page Token use (#3141, contracts/ui.md): `/token-use?of=task|session|project|coordinator&id=<id>&period=d30&sort=…`,
// its own address, so a reload keeps it and Back returns to the list it was opened from. Like Settings it fills the window, with one
// bar of its own.
import React, { useCallback } from "react";
import { useLocalSearchParams, useRouter } from "expo-router";
import type { Period, SubjectKind, TokenSubject } from "@micold/protocol";
import { windowDesk } from "../../src/features/coordination/desk/address";
import { QuestionNotifier } from "../../src/features/coordination/QuestionNotifier";
import { SnapshotProvider } from "../../src/features/platform/sidebar/SnapshotProvider";
import { periodOf } from "../../src/features/sessions/tokenUse/PeriodField";
import { useOpenTokenUse } from "../../src/features/sessions/tokenUse/open";
import { TokenUsePage } from "../../src/features/sessions/tokenUse/TokenUsePage";
import { useTitle } from "../../src/i18n/useTitle";

const KINDS: readonly SubjectKind[] = ["task", "session", "project", "coordinator"];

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
  const { of, id, sort, period } = useLocalSearchParams<{ of?: string; id?: string; sort?: string; period?: string }>();
  const onBack = useCallback(() => {
    if (router.canGoBack()) router.back();
    else router.replace(windowDesk() as never);
  }, [router]);
  const onSort = useCallback((next: string) => router.setParams({ sort: next }), [router]);
  const onPeriod = useCallback((next: Period) => router.setParams({ period: next }), [router]);
  const onOpen = useOpenTokenUse();
  const subject: TokenSubject = { kind: KINDS.find((k) => k === of) ?? "task", id: id ?? "" };
  return (
    <>
      <QuestionNotifier />
      <TokenUsePage key={`${subject.kind}/${subject.id}`} subject={subject} period={periodOf(period)} onPeriod={onPeriod} sort={sort ?? "total"} onSort={onSort} onBack={onBack} onOpen={onOpen} />
    </>
  );
}
