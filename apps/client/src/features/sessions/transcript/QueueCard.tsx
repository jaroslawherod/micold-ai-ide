// The messages that wait in a session's queue, above its composer (#3001 US2, US3): what they say, and for
// one who may write, edit, take back, remove and the release of a queue on hold. An open edit, a take-back
// on its way and a notice are drafts of the session (platform/drafts): they outlive a remount, and an
// answer that comes while another session is shown reaches its own.
import React, { useEffect, useRef, useState } from "react";
import { ScrollView, type ScrollViewInstance, View } from "react-native";
import type { DaemonId, QueuedView, SessionId, SessionInputView } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { errorKeyOf } from "../../../platform/api/errors";
import { useMayChange } from "../../../platform/api/useMayChange";
import { useDraft } from "../../../platform/drafts";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { QUEUE_FOLDED_HEIGHT, QUEUE_HOLD_REASON_HEIGHT, QUEUE_EDIT_MAX_HEIGHT, QUEUE_MAX_HEIGHT, QUEUE_MAX_HEIGHT_TIGHT, YIELDS } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppCard, AppListRow, AppPill, AppText, type BannerTone } from "../../../ui";
import { ConfirmDialog } from "../../../ui/ConfirmDialog";
import { FoldToggle } from "../../../ui/FoldToggle";
import { IconAction } from "../../../ui/IconAction";
import { putBack, useComposerDraft, useQueueTake } from "./composerDraft";
import { lastOpen } from "./opens";
import { QueuedEdit } from "./QueuedEdit";
import { editRefused, editRequest, holdOf, isGone, needsReopen, settled, shownEdit, startEdit, startTake, takeLost, type QueueEdit } from "./queue";
import { oneLine } from "./toolCards";

/** What the last action came to, when it did not do what was asked. */
interface Notice {
  tone: BannerTone;
  id: MessageId;
  reason?: MessageId;
  /** The pictures that are lost. */
  pictures?: string[];
}

/** How much of a message its buttons' names carry. */
const NAME_LENGTH = 40;
const NO_QUEUE: readonly QueuedView[] = [];

type Focusable = { focus?: () => void; querySelector?: (selector: string) => Focusable | null };

export interface QueueCardProps {
  daemon: DaemonId;
  sessionId: SessionId;
  input: SessionInputView | null;
  /** The transcript is live and connected: the input can be trusted and changed. */
  enabled: boolean;
  /** Which open of a transcript `input` belongs to; a later open has a greater number. */
  opened: number;
  /** Little height is left for the view: the card starts folded to its header. */
  tight?: boolean;
  /** It is `tight` by its own height alone, nothing above it gives way: a message is edited in the full form there. */
  low?: boolean;
  /** Told while a message is edited: the form with its Save goes before the conversation's last lines. */
  onEditing?: (editing: boolean) => void;
  /** While true the folded card gives its place to a notice that needs it. */
  giveWay?: boolean;
  /** The height the card needs in a `tight` view; 0 without it. */
  onWantsHeight?: (height: number) => void;
  /** The most it may keep of the view when all give way: its notice and header scroll in less than they need. */
  room?: number;
  /** Told the height that the card and its notice never give up; 0 without them. */
  onLeastHeight?: (height: number) => void;
  /** Gives the focus to the composer. */
  focusComposer(): void;
  /** Opens the transcript again: its first input shows what a change without an answer came to. */
  reopen(): void;
}

export function QueueCard({ daemon, sessionId, input, enabled, opened, tight = false, low = false, onEditing, giveWay = false, onWantsHeight, onLeastHeight, room = Infinity, focusComposer, reopen }: QueueCardProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const ref = { daemon, session: sessionId };
  const draft = useComposerDraft(sessionId);
  const [storedEdit, setEdit] = useDraft<QueueEdit | null>(`queue-edit:${sessionId}`, null);
  const [take, setTake] = useQueueTake(sessionId);
  const [notice, setNotice] = useDraft<Notice | null>(`queue-notice:${sessionId}`, null);
  const [removing, setRemoving] = useState<{ id: number; at: number; busy: boolean; failure: MessageId | null } | null>(null);
  const [releasing, setReleasing] = useState(false);
  const [unfolded, setUnfolded] = useState(false);
  const [headerHeight, setHeaderHeight] = useState(0);
  const [noticeHeight, setNoticeHeight] = useState(0);
  const latest = useRef(input);
  latest.current = input;

  const queue = input?.queue ?? NO_QUEUE;
  const hold = holdOf(input, enabled);
  const edit = storedEdit && mayChange ? shownEdit(storedEdit, input, enabled) : null;

  // The focus goes back to where the user was once the change is on screen (FR-021).
  const editButtons = useRef(new Map<number, Focusable>());
  const focusNext = useRef<{ entry: number; at: number; when: "listed" | "removed" } | null>(null);
  useEffect(() => {
    const next = focusNext.current;
    if (!next) return;
    const listed = queue.some((q) => q.id === next.entry);
    // Not on screen yet: the row still is, or the form is still in the row's place.
    if (next.when === "removed" ? listed : edit !== null) return;
    focusNext.current = null;
    const target = listed ? next.entry : next.when === "removed" ? queue[Math.min(next.at, queue.length - 1)]?.id : undefined;
    const to = target === undefined ? undefined : editButtons.current.get(target);
    // On the web the node is the button's surface, and the button is in it.
    if (to) (to.querySelector?.("button, [tabindex]") ?? to).focus?.();
    else focusComposer();
  });

  // A take-back without an answer: the next open of the transcript shows where the message is (data-model.md
  // *Take back*). The queue on screen may be from before the message left it.
  const ask = needsReopen(take, enabled, opened);
  useEffect(() => {
    if (ask) reopen();
    // Once for each loss: `reopen` is made anew on every render.
  }, [ask]);
  useEffect(() => {
    if (!take?.lost) return;
    const where = settled(take, input, enabled, opened);
    if (where === "wait") return;
    setTake(null);
    if (where === "queued") {
      setNotice({ tone: "error", id: "queue.takeFailed", reason: take.lost.reason });
      return;
    }
    putBack(draft, { text: take.text, images: [] });
    setNotice({ tone: "warning", id: "queue.taken", pictures: take.pictures });
  });

  const save = () => {
    if (!edit) return;
    setEdit({ ...edit, phase: "saving", failure: null });
    orchestrator.editQueued(ref, edit.entry, editRequest(edit)).then(
      () => {
        focusNext.current = { entry: edit.entry, at: 0, when: "listed" };
        setEdit(null);
      },
      (err: unknown) => setEdit((now) => (now ? editRefused(now, err, latest.current) : now)),
    );
  };
  const closeEdit = () => {
    if (edit) focusNext.current = { entry: edit.entry, at: 0, when: "listed" };
    setEdit(null);
  };
  const takeBack = (q: QueuedView) => {
    const asked = startTake(q, queue);
    setNotice(null);
    setTake(asked);
    // An answer that comes after the drafts were dropped is not the next person's.
    const becomes = (next: ReturnType<typeof takeLost>): boolean => {
      let held = false;
      setTake((now) => {
        held = now === asked;
        return held ? next : now;
      });
      return held;
    };
    orchestrator.takeQueued(ref, q.id).then(
      (message) => {
        if (!becomes(null)) return;
        putBack(draft, message);
        focusComposer();
      },
      (err: unknown) => {
        const lost = takeLost(asked, err, lastOpen());
        if (becomes(lost) && !lost) setNotice(isGone(err) ? { tone: "info", id: "queue.gone" } : { tone: "error", id: "queue.takeFailed", reason: errorKeyOf(err) });
      },
    );
  };
  const remove = () => {
    if (!removing) return;
    setRemoving({ ...removing, busy: true, failure: null });
    setNotice(null);
    orchestrator.removeQueued(ref, removing.id).then(
      () => {
        focusNext.current = { entry: removing.id, at: removing.at, when: "removed" };
        setRemoving(null);
      },
      (err: unknown) => {
        if (!isGone(err)) {
          setRemoving({ ...removing, busy: false, failure: errorKeyOf(err) });
          return;
        }
        focusNext.current = { entry: removing.id, at: removing.at, when: "removed" };
        setRemoving(null);
        setNotice({ tone: "info", id: "queue.gone" });
      },
    );
  };
  const release = () => {
    setReleasing(true);
    setNotice(null);
    orchestrator.releaseQueue(ref).then(
      () => {
        setReleasing(false);
        focusComposer();
      },
      (err: unknown) => {
        setReleasing(false);
        setNotice({ tone: "error", id: "queue.sendFailed", reason: errorKeyOf(err) });
      },
    );
  };

  const drafting = draft.text !== "" || draft.pictures.length > 0;
  const open = !tight || unfolded || edit !== null;
  // A form below the first rows is brought to the top of the list, its buttons with it.
  const list = useRef<ScrollViewInstance>(null);
  const form = edit ? (
    <View key="edit" onLayout={(e) => list.current?.scrollTo({ y: e.nativeEvent.layout.y, animated: false })}>
      <QueuedEdit edit={edit} enabled={enabled && input !== null} onChange={setEdit} onSave={save} onClose={closeEdit} />
    </View>
  ) : null;
  const row = (q: QueuedView, at: number) => {
    if (form && edit?.entry === q.id) return form;
    const text = oneLine(q.text) || t("queue.pictureOnly");
    const name = text.length > NAME_LENGTH ? `${text.slice(0, NAME_LENGTH)}…` : text;
    const blocked = take ? t("queue.takeBackBusy") : drafting ? t("queue.takeBackBlocked") : undefined;
    return (
      <AppListRow
        key={q.id}
        testID="queue-row"
        title={text}
        {...(q.pictures.length > 0 ? { subtitle: q.pictures.map((p) => p.name).join(", ") } : {})}
        trailing={
          mayChange ? (
            <View style={{ flexDirection: "row" }}>
              <IconAction
                ref={(node) => {
                  if (node) editButtons.current.set(q.id, node as unknown as Focusable);
                  else editButtons.current.delete(q.id);
                }}
                testID="queue-edit-open"
                icon="pencil-outline"
                label={t("queue.edit", { text: name })}
                disabled={!enabled || edit !== null}
                {...(edit ? { disabledReason: t("queue.editBusy") } : {})}
                onPress={() => {
                  setNotice(null);
                  setEdit(startEdit(q));
                }}
              />
              <IconAction testID="queue-take-back" icon="undo-variant" label={t("queue.takeBack", { text: name })} disabled={!enabled || blocked !== undefined} {...(blocked ? { disabledReason: blocked } : {})} onPress={() => takeBack(q)} />
              <IconAction testID="queue-remove-open" icon="trash-can-outline" label={t("queue.remove", { text: name })} disabled={!enabled} onPress={() => setRemoving({ id: q.id, at, busy: false, failure: null })} />
            </View>
          ) : undefined
        }
      />
    );
  };

  const lost = notice?.pictures && notice.pictures.length > 0 ? t("queue.takenPictures", { names: notice.pictures.join(", ") }) : null;
  const showNotice = notice !== null && mayChange;
  const showCard = (queue.length > 0 || form !== null) && (open || !giveWay);
  // The list, which holds the reason of the hold in a tight view, is folded: the header says it.
  const foldedReason = tight && !open && hold === "stopped";
  const wants = !tight || !showCard ? 0 : QUEUE_FOLDED_HEIGHT + (open ? QUEUE_MAX_HEIGHT_TIGHT : foldedReason ? QUEUE_HOLD_REASON_HEIGHT : 0);
  useEffect(() => onWantsHeight?.(wants), [onWantsHeight, wants]);
  const editing = edit !== null;
  useEffect(() => onEditing?.(editing), [onEditing, editing]);
  const listMost = editing && (low || !tight) ? QUEUE_EDIT_MAX_HEIGHT : tight ? QUEUE_MAX_HEIGHT_TIGHT : QUEUE_MAX_HEIGHT;
  const own = (showNotice ? noticeHeight : 0) + (showNotice && showCard ? spacing.sm : 0) + (showCard ? headerHeight : 0);
  const least = Math.min(own, Math.max(0, room));
  useEffect(() => onLeastHeight?.(least), [onLeastHeight, least]);
  const hint: MessageId | null = hold === "held" ? (mayChange ? "queue.holdHint" : null) : hold === "stopped" ? (mayChange ? "queue.holdStopped" : "queue.holdStoppedReader") : null;
  const holdHint = hint ? (
    <AppText role="caption" tone="muted">
      {t(hint)}
    </AppText>
  ) : null;
  return (
    <>
      {showNotice || showCard ? (
        // The list gives way before the composer below it does; the header and the notice only where a view is too
        // low for them and for Send: they then scroll here.
        <ScrollView style={{ flexGrow: 0, flexShrink: YIELDS, minHeight: least }} contentContainerStyle={{ flexShrink: 1, minHeight: own, gap: spacing.sm }}>
          {showNotice ? (
            <View onLayout={(e) => setNoticeHeight(e.nativeEvent.layout.height)}>
              <AppBanner
                tone={notice.tone}
                testID="queue-notice"
                text={[t(notice.id), notice.reason ? t(notice.reason) : null, lost].filter((x) => x !== null).join(" ")}
                action={{ label: t("common.close"), testID: "queue-notice-close", onPress: () => setNotice(null) }}
              />
            </View>
          ) : null}
          {showCard ? (
            <AppCard testID="queue-card" padding="sm" gap="xs" shrink>
              <View testID="queue-header" onLayout={(e) => setHeaderHeight(e.nativeEvent.layout.height + CARD_EDGES)} style={{ gap: spacing.xs }}>
                <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
                  {queue.length === 0 ? null : tight && !edit ? (
                    <FoldToggle open={open} label={t("queue.title", { count: queue.length })} onToggle={() => setUnfolded((o) => !o)} />
                  ) : (
                    <AppText role="heading">{t("queue.title", { count: queue.length })}</AppText>
                  )}
                  {hold === "none" ? null : (
                    <View testID="queue-hold" accessibilityLiveRegion="polite">
                      <AppPill tone="warning" icon="pause" label={t("queue.onHold")} />
                    </View>
                  )}
                  {hold === "held" && mayChange ? <AppButton testID="queue-send" emphasis="tonal" compact label={t("queue.send")} disabled={!enabled || releasing} onPress={release} /> : null}
                  </View>
                {!tight || foldedReason ? holdHint : null}
                {!tight && drafting && mayChange && enabled && queue.length > 0 ? (
                  <AppText role="caption" tone="muted">
                    {t("queue.takeBackBlocked")}
                  </AppText>
                ) : null}
              </View>
              {open ? (
                <ScrollView ref={list} testID="queue-list" style={{ flexGrow: 0, flexShrink: 1, minHeight: 0, maxHeight: listMost }}>
                  {tight ? holdHint : null}
                  {queue.map(row)}
                  {form && !queue.some((q) => q.id === edit?.entry) ? form : null}
                </ScrollView>
              ) : null}
            </AppCard>
          ) : null}
        </ScrollView>
      ) : null}
      {removing ? (
        <ConfirmDialog
          testID="queue-remove"
          title={t("queue.removeTitle")}
          body={t("queue.removeConfirm")}
          confirmLabel={t("queue.removeAction")}
          cancelLabel={t("common.cancel")}
          busy={removing.busy}
          failure={removing.failure ? `${t("queue.removeFailed")} ${t(removing.failure)}` : null}
          onConfirm={remove}
          onDismiss={() => setRemoving(null)}
        />
      ) : null}
    </>
  );
}

/** The card's own padding and border around its header. */
const CARD_EDGES = 2 * spacing.sm + 2;
