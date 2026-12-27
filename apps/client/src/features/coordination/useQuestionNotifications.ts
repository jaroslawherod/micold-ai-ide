// One notification per newly escalated question (#2778 M4, US9, FR-044): the first snapshot sets the
// baseline (questions already waiting are listed, not notified); after that each question that
// starts waiting for the user is notified once, while the page is hidden or another page is open.
import { useEffect, useRef } from "react";
import { useT } from "../../i18n/IntlProvider";
import { pageHidden, showNotification } from "../../platform/notify";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { needsYouQuestions, questionsToNotify } from "./child";
import { projectLabel } from "./coordinatorCauseKey";
import { openCoordinator } from "./desk/address";
import { questionTitle } from "./workerTuning";

export function useQuestionNotifications(): void {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const seen = useRef<Set<string> | null>(null);
  useEffect(() => {
    if (!snapshot) return;
    const waiting = needsYouQuestions(snapshot);
    if (seen.current) {
      for (const q of questionsToNotify(seen.current, waiting)) {
        const coordinator = snapshot.coordinators?.find(
          (c) => c.id === q.coordinator,
        );
        if (pageHidden() || !onCoordinatorPage(q.coordinator)) {
          showNotification(
            t("needsYou.notifyTitle"),
            t("needsYou.notifyBody", {
              coordinator: coordinator?.name ?? "",
              subject: questionTitle(t, q, (identity) => projectLabel(identity, snapshot.projects)),
            }),
            () => openCoordinator(q.coordinator),
          );
        }
      }
    } else {
      seen.current = new Set();
    }
    for (const q of waiting) seen.current.add(q.request_id);
  }, [snapshot, t]);
}

/** Whether this window shows coordinator `id`'s page now. */
function onCoordinatorPage(id: string): boolean {
  if (typeof location === "undefined") return false;
  return (
    location.pathname.endsWith("/coordinator") &&
    new URLSearchParams(location.search).get("id") === id
  );
}
