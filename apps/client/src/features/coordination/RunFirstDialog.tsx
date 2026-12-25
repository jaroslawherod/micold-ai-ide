// Run a task before all others (#2956 US2, FR-019): what is full, which tasks have the room, and which
// of them go on hold for it, chosen by the user. It says whether the choice is enough; confirmed without
// it, the task is marked and gets the next room that is free.
import React, { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { ActivityIndicator, Button, Dialog, Text } from "react-native-paper";
import type { FirstRoom, TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useRequest } from "../../platform/api/useRequest";
import { AppDialog } from "../../ui/AppDialog";
import { Choice } from "../../ui/Choice";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { isEnded, stillShort } from "./board";
import { Mark } from "./Mark";
import { useRoomText } from "./useItemText";

const LIST_HEIGHT = 320;

export function RunFirstDialog({ task: opened, onDismiss }: { task: TaskRow; onDismiss(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const text = useRoomText();
  const read = useRequest();
  const order = useRequest();
  const [room, setRoom] = useState<FirstRoom | null>(null);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const { run: runRead } = read;
  const load = () => runRead(() => orchestrator.getFirstRoom(opened.id), setRoom);
  // Who has the room is read again when a task moved: what another window did is seen here.
  const places = (tasks ?? []).map((x) => `${x.id}:${x.phase}:${x.holds_slot}:${!!x.hold}:${x.after ?? ""}`).join();
  useEffect(() => {
    runRead(() => orchestrator.getFirstRoom(opened.id), setRoom);
  }, [runRead, orchestrator, opened.id, places]);
  const live = tasks?.find((x) => x.id === opened.id);
  // The user's own order changes the task before its answer is here: that is no news to them.
  const gone = !order.busy && (!live || isEnded(live));
  const takers = room?.takers ?? [];
  const picks = new Set(takers.filter((x) => x.pickable && picked.has(x.task)).map((x) => x.task));
  const short = room ? stillShort(room, picks) : [];
  const enough = short.length === 0;
  const toggle = (id: string) => {
    const next = new Set(picks);
    if (!next.delete(id)) next.add(id);
    setPicked(next);
  };
  const said = !room
    ? ""
    : room.full.length === 0
      ? t("board.first.dialog.free")
      : enough
        ? t("board.first.dialog.enough", { count: picks.size })
        : t("board.first.dialog.short", { rooms: short.map((f) => t("board.first.dialog.shortOf", { count: f.short, room: text.full(f) })).join("; ") });
  return (
    <AppDialog
      visible
      onDismiss={onDismiss}
      busy={order.busy}
      title={t("board.first.dialog.title", { title: opened.title })}
      testID="run-first-dialog"
      actions={
        <>
          <Button testID="run-first-cancel" onPress={onDismiss} disabled={order.busy}>
            {t("board.first.dialog.cancel")}
          </Button>
          <Button mode="contained" testID="run-first-submit" disabled={order.busy || gone || !room} onPress={() => order.run(() => orchestrator.runTaskFirst(opened.id, [...picks]), onDismiss)}>
            {t("board.first.run.short")}
          </Button>
        </>
      }
    >
      <Dialog.Content style={{ gap: spacing.sm, paddingHorizontal: 0 }}>
        <Text variant="bodyMedium">{t("board.first.dialog.hint")}</Text>
        {room === null && !read.failure ? <ActivityIndicator testID="run-first-loading" accessibilityLabel={t("board.first.dialog.loading")} /> : null}
        {read.failure ? (
          <View style={{ gap: spacing.xs, alignItems: "flex-start" }}>
            <Text accessibilityRole="alert" variant="bodySmall" testID="run-first-unread">
              {t(read.failure)}
            </Text>
            <Button mode="outlined" testID="run-first-again" disabled={read.busy} onPress={load}>
              {t("board.first.dialog.again")}
            </Button>
          </View>
        ) : null}
        {room?.after ? <Mark testID="run-first-after" icon="timer-sand" text={t(room.after.on_hold ? "board.first.lacks.heldDependency" : "board.first.lacks.dependency", { title: room.after.title })} /> : null}
        {room && room.full.length > 0 ? (
          <>
            {room.full.map((full) => (
              <Mark key={JSON.stringify(full.room)} icon="minus-circle-outline" text={t("board.first.dialog.full", { room: text.full(full) })} />
            ))}
            {takers.length > 0 ? (
              <ScrollView testID="run-first-takers" style={{ maxHeight: LIST_HEIGHT }} role="group" accessibilityLabel={t("board.first.dialog.takers")}>
                {takers.map((x) =>
                  x.pickable ? (
                    <Choice key={x.task} role="checkbox" testID={`run-first-pick-${x.task}`} label={x.title} detail={text.taker(x)} checked={picks.has(x.task)} disabled={order.busy} onPress={() => toggle(x.task)} />
                  ) : (
                    <View key={x.task} testID={`run-first-before-${x.task}`} style={{ paddingVertical: spacing.xs }}>
                      <Text variant="bodyMedium">{x.title}</Text>
                      <Text variant="bodySmall">{t("board.first.dialog.before", { state: text.taker(x) })}</Text>
                    </View>
                  ),
                )}
              </ScrollView>
            ) : (
              <Text variant="bodySmall" testID="run-first-none">
                {t("board.first.dialog.none")}
              </Text>
            )}
          </>
        ) : null}
        {/* There before it says anything, so that a screen reader hears each change of it. */}
        <View accessibilityLiveRegion="polite">
          {said ? <Mark testID="run-first-enough" icon={enough ? "check-circle-outline" : "alert-circle-outline"} text={said} /> : null}
        </View>
        {gone ? (
          <Text accessibilityRole="alert" variant="bodySmall" testID="run-first-gone">
            {t("refusal.queue.taskFinished")}
          </Text>
        ) : null}
        {order.failure && !gone ? (
          <Text accessibilityRole="alert" variant="bodySmall" testID="run-first-failure">
            {t(order.failure)}
          </Text>
        ) : null}
      </Dialog.Content>
    </AppDialog>
  );
}
