// Finished items are shown a page at a time, the recent ones first; older ones, which the feed leaves
// out, are read on request (#3549).
import React, { useState } from "react";
import { View } from "react-native";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { AppBanner } from "../../ui/AppBanner";
import { AppButton } from "../../ui";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

/** The finished items of one list that show at first, and that each press adds. */
export const OLDER_PAGE = 20;

/**
 * The first page of `items`, which are newest first, and the control that shows more; null when all are
 * shown. `older` counts those the feed leaves out, of `coordinators`, until they are read.
 */
export function useOlder<T>(items: readonly T[], older: number, coordinators: readonly string[], testID: string) {
  const t = useT();
  const load = useSnapshot((s) => s.loadOlder);
  const read = useSnapshot((s) => coordinators.every((c) => s.loadedOlder.has(c)));
  const [pages, setPages] = useState(1);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<MessageId | null>(null);
  const unread = read ? 0 : older;
  const shown = items.slice(0, pages * OLDER_PAGE);
  const left = items.length - shown.length + unread;
  const more = () => {
    setFailed(null);
    if (unread === 0) return setPages((n) => n + 1);
    setBusy(true);
    load(coordinators).then(
      () => {
        setBusy(false);
        setPages((n) => n + 1);
      },
      (err: unknown) => {
        setBusy(false);
        setFailed(errorKeyOf(err));
      },
    );
  };
  const control =
    left > 0 ? (
      <View style={{ alignSelf: "flex-start" }}>
        {failed ? <AppBanner tone="error" testID={`${testID}-failed`} text={t("list.olderFailed", { reason: t(failed) })} /> : null}
        <AppButton compact testID={testID} label={t("list.showOlder", { count: left })} disabled={busy} loading={busy} onPress={more} />
      </View>
    ) : null;
  return { shown, total: items.length + unread, control };
}
