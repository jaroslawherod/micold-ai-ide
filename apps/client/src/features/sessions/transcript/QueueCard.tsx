// The messages that wait in a session's queue, above its composer (#3001 US2, US3): what they say, and for
// one who may write, edit, take back, remove and the release of a queue on hold. Send now hands them to the agent
// during its turn; until it received them they are shown apart (#3218). An open edit, a take-back
// on its way and a notice are drafts of the session (platform/drafts): they outlive a remount, and an
// answer that comes while another session is shown reaches its own.
import React, { useEffect, useRef, useState } from "react";
import { ScrollView, type ScrollViewInstance, useWindowDimensions, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { SessionCommand, DaemonId, HandedView, QueuedView, SessionId, SessionInputView } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { errorKeyOf } from "../../../platform/api/errors";
import { useMayChange } from "../../../platform/api/useMayChange";
import { useDraft } from "../../../platform/drafts";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { isWide, QUEUE_FOLDED_HEIGHT, QUEUE_HOLD_REASON_HEIGHT, QUEUE_EDIT_MAX_HEIGHT, QUEUE_MAX_HEIGHT, QUEUE_MAX_HEIGHT_TIGHT, YIELDS } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppCard, AppPill, AppText, type BannerTone } from "../../../ui";
import { ConfirmDialog } from "../../../ui/ConfirmDialog";
import { FoldToggle } from "../../../ui/FoldToggle";
import { putBack, useComposerDraft, useQueueTake } from "./composerDraft";
import { HandedOver } from "./HandedOver";
import { lastOpen } from "./opens";
import { QueuedEdit } from "./QueuedEdit";
import { QueueRow, type Focusable, type RowControl } from "./QueueRow";
import { editRefused, editRequest, handedGroups, holdOf, isGone, needsReopen, offersInterrupt, offersSendAll, offersSendNow, settled, shownEdit, startEdit, startTake, takeLost, waitsForTurnEnd, type QueueEdit } from "./queue";

/** What the last action came to, when it did not do what was asked. */
interface Notice {
  tone: BannerTone;
  id: MessageId;
  reason?: MessageId;
  /** The pictures that are lost. */
  pictures?: string[];
}

const NO_QUEUE: readonly QueuedView[] = [];

export interface QueueCardProps {
  daemon: DaemonId;
  sessionId: SessionId;
  input: SessionInputView | null;
  /** The transcript is live and connected: the input can be trusted and changed. */
  enabled: boolean;
  /** A command of the main agent runs: what is handed over is received when it finishes. */
  commandRuns: boolean;
  /** A permission request or a question waits for an answer: an interrupt withdraws it. */
  asked: boolean;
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
  /** The session's own command list (#2351), for the edit of a waiting message. */
  commands?: readonly SessionCommand[] | null;
}

export function QueueCard({ daemon, sessionId, input, enabled, commandRuns, asked, opened, tight = false, low = false, onEditing, giveWay = false, onWantsHeight, onLeastHeight, room = Infinity, focusComposer, reopen, commands = null }: QueueCardProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { colors } = useTheme();
  const ref = { daemon, session: sessionId };
  const draft = useComposerDraft(sessionId);
  const [storedEdit, setEdit] = useDraft<QueueEdit | null>(`queue-edit:${sessionId}`, null);
  const [take, setTake] = useQueueTake(sessionId);
  const [notice, setNotice] = useDraft<Notice | null>(`queue-notice:${sessionId}`, null);
  const [removing, setRemoving] = useState<{ id: number; at: number; busy: boolean; failure: MessageId | null } | null>(null);
  const [releasing, setReleasing] = useState(false);
  // The warning of Interrupt and send now, with the turn that was open when it opened.
  const [interrupting, setInterrupting] = useState<{ turn: number; id: number; at: number; busy: boolean } | null>(null);
  // The messages whose Send now is on its way.
  const [sending, setSending] = useState<readonly number[]>([]);
  const [sendingAll, setSendingAll] = useState(false);
  // The card's own width decides; until it is laid out the window's does.
  const windowWidth = useWindowDimensions().width;
  const [cardWidth, setCardWidth] = useState<number | null>(null);
  const narrow = !isWide(cardWidth ?? windowWidth);
  const [unfolded, setUnfolded] = useState(false);
  const [headerHeight, setHeaderHeight] = useState(0);
  const [noticeHeight, setNoticeHeight] = useState(0);
  const latest = useRef(input);
  latest.current = input;

  const queue = input?.queue ?? NO_QUEUE;
  const handed = handedGroups(input, commandRuns);
  const hold = holdOf(input, enabled);
  const edit = storedEdit && mayChange ? shownEdit(storedEdit, input, enabled) : null;

  // The focus goes back to where the user was once the change is on screen (FR-021).
  const controls = useRef({ send: new Map<number, Focusable>(), edit: new Map<number, Focusable>(), more: new Map<number, Focusable>() });
  const register = (id: number) => (control: RowControl, node: Focusable | null) => {
    if (node) controls.current[control].set(id, node);
    else controls.current[control].delete(id);
  };
  const sendAll = useRef<React.ComponentRef<typeof View>>(null);
  const focusOn = (node: Focusable | null | undefined) => {
    // On the web the node is the button's surface, and the button is in it.
    if (node) (node.querySelector?.("button, [tabindex]") ?? node).focus?.();
    else focusComposer();
  };
  const focusNext = useRef<{ entry: number; at: number; when: "listed" | "removed" | "sent" } | { stays: () => Focusable | null | undefined } | null>(null);
  useEffect(() => {
    const next = focusNext.current;
    if (!next) return;
    if ("stays" in next) {
      focusNext.current = null;
      focusOn(next.stays());
      return;
    }
    const listed = queue.some((q) => q.id === next.entry);
    // Not on screen yet: the row still is, or the form is still in the row's place.
    if (next.when === "listed" ? edit !== null : listed) return;
    focusNext.current = null;
    const target = next.when === "listed" ? (listed ? next.entry : undefined) : queue[next.when === "sent" ? next.at : Math.min(next.at, queue.length - 1)]?.id;
    const { send, edit: edits } = controls.current;
    const to = target === undefined ? undefined : ((next.when === "sent" ? send.get(target) : undefined) ?? edits.get(target));
    focusOn(to);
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
    if (where === "handed") {
      setNotice({ tone: "info", id: "queue.gone" });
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
  // What is said is only why: after a lost answer the messages may be handed over all the same.
  const sendRefused = (err: unknown) => setNotice(isGone(err) ? { tone: "info", id: "queue.gone" } : { tone: "error", id: errorKeyOf(err) });
  const sendNow = (q: QueuedView, at: number) => {
    setNotice(null);
    setSending((now) => [...now, q.id]);
    const answered = () => setSending((now) => now.filter((id) => id !== q.id));
    orchestrator.sendNow(ref, [q.id]).then(
      () => {
        focusNext.current = { entry: q.id, at, when: "sent" };
        answered();
      },
      (err: unknown) => {
        focusNext.current = isGone(err) ? { entry: q.id, at, when: "sent" } : { stays: () => controls.current.send.get(q.id) };
        answered();
        sendRefused(err);
      },
    );
  };
  const sendAllNow = () => {
    setNotice(null);
    setSendingAll(true);
    // One on its way to the prompt is not sent too.
    orchestrator.sendNow(ref, queue.filter((q) => q.id !== take?.entry).map((q) => q.id)).then(
      () => {
        setSendingAll(false);
        focusComposer();
      },
      (err: unknown) => {
        focusNext.current = { stays: () => sendAll.current as Focusable | null };
        setSendingAll(false);
        sendRefused(err);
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

  const interrupts = (message: QueuedView | HandedView, at: number) => {
    const turn = input?.turn;
    if (!mayChange || turn?.phase !== "busy" || !offersInterrupt(input, message)) return undefined;
    return () => {
      setNotice(null);
      setInterrupting({ turn: turn.turn, id: message.id, at, busy: false });
    };
  };
  const interrupt = () => {
    if (!interrupting) return;
    const { turn, id, at } = interrupting;
    setInterrupting({ ...interrupting, busy: true });
    setSending((now) => [...now, id]);
    const answered = () => {
      setSending((now) => now.filter((other) => other !== id));
      setInterrupting(null);
    };
    orchestrator.interruptAndSend(ref, turn, id).then(
      () => {
        focusNext.current = { entry: id, at, when: "sent" };
        answered();
      },
      (err: unknown) => {
        focusNext.current = isGone(err) ? { entry: id, at, when: "sent" } : { stays: () => controls.current.more.get(id) };
        answered();
        sendRefused(err);
      },
    );
  };

  const drafting = draft.text !== "" || draft.pictures.length > 0;
  const open = !tight || unfolded || edit !== null;
  // A form below the first rows is brought to the top of the list, its buttons with it.
  const list = useRef<ScrollViewInstance>(null);
  const form = edit ? (
    <View key="edit" onLayout={(e) => list.current?.scrollTo({ y: e.nativeEvent.layout.y, animated: false })}>
      <QueuedEdit edit={edit} enabled={enabled && input !== null} onChange={setEdit} onSave={save} onClose={closeEdit} commands={commands} />
    </View>
  ) : null;
  const blocked = take ? t("queue.takeBackBusy") : drafting ? t("queue.takeBackBlocked") : undefined;
  const row = (q: QueuedView, at: number) =>
    form && edit?.entry === q.id ? (
      form
    ) : (
      <QueueRow
        key={q.id}
        message={q}
        narrow={narrow}
        mayChange={mayChange}
        enabled={enabled && !sending.includes(q.id)}
        sends={offersSendNow(q, input)}
        beingTaken={take?.entry === q.id}
        betweenTurns={waitsForTurnEnd(q, input)}
        editBusy={edit !== null}
        takeBlocked={blocked}
        register={register(q.id)}
        onSend={() => sendNow(q, at)}
        onEdit={() => {
          setNotice(null);
          setEdit(startEdit(q));
        }}
        onTakeBack={() => takeBack(q)}
        onRemove={() => setRemoving({ id: q.id, at, busy: false, failure: null })}
        onInterrupt={interrupts(q, at)}
      />
    );

  const lost = notice?.pictures && notice.pictures.length > 0 ? t("queue.takenPictures", { names: notice.pictures.join(", ") }) : null;
  const showNotice = notice !== null && mayChange;
  const showCard = (queue.length > 0 || handed.length > 0 || form !== null) && (open || !giveWay);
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
  const sendsAll = mayChange && offersSendAll(input);
  const releases = hold === "held" && mayChange;
  const allHint = sendsAll && editing ? (
    <AppText role="caption" tone="muted">
      {t("queue.editBusy")}
    </AppText>
  ) : null;
  const messages = handed.reduce((n, g) => n + g.messages.length, 0);
  const title = queue.length > 0 ? t("queue.title", { count: queue.length }) : messages > 0 ? t("queue.handedTitle", { count: messages }) : null;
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
              <View testID="queue-header" onLayout={({ nativeEvent: { layout } }) => {
                setHeaderHeight(layout.height + CARD_EDGES);
                setCardWidth(layout.width + CARD_EDGES);
              }} style={{ gap: spacing.xs }}>
                <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
                  {title === null ? null : tight && !edit ? (
                    <FoldToggle open={open} label={title} onToggle={() => setUnfolded((o) => !o)} />
                  ) : (
                    <AppText role="heading">{title}</AppText>
                  )}
                  {hold === "none" ? null : (
                    <View testID="queue-hold" accessibilityLiveRegion="polite">
                      <AppPill tone="warning" icon="pause" label={t("queue.onHold")} />
                    </View>
                  )}
                  {sendsAll && open ? (
                    <View ref={sendAll}>
                      <AppButton testID="queue-send-all" emphasis={releases ? "text" : "tonal"} compact label={t("queue.sendAll")} disabled={!enabled || sendingAll || editing} onPress={sendAllNow} />
                    </View>
                  ) : null}
                  {releases ? <AppButton testID="queue-send" emphasis="tonal" compact label={t("queue.send")} disabled={!enabled || releasing} onPress={release} /> : null}
                </View>
                {!tight || foldedReason ? holdHint : null}
                {!tight ? allHint : null}
                {!tight && drafting && mayChange && enabled && queue.length > 0 ? (
                  <AppText role="caption" tone="muted">
                    {t("queue.takeBackBlocked")}
                  </AppText>
                ) : null}
              </View>
              {open ? (
                <ScrollView ref={list} testID="queue-list" style={{ flexGrow: 0, flexShrink: 1, minHeight: 0, maxHeight: listMost }}>
                  {tight ? holdHint : null}
                  {tight ? allHint : null}
                  <HandedOver groups={handed} interrupts={(m) => interrupts(m, 0)} enabled={(id) => enabled && !sending.includes(id)} register={(id, node) => register(id)("more", node)} />
                  {handed.length > 0 && (queue.length > 0 || form) ? <View testID="queue-divider" style={{ height: 1, marginVertical: spacing.xs, backgroundColor: colors.outlineVariant }} /> : null}
                  {queue.map(row)}
                  {form && !queue.some((q) => q.id === edit?.entry) ? form : null}
                </ScrollView>
              ) : null}
            </AppCard>
          ) : null}
        </ScrollView>
      ) : null}
      {interrupting ? (
        <ConfirmDialog
          testID="queue-interrupt-dialog"
          title={t("queue.interrupt")}
          body={asked ? `${t("queue.interruptBody")} ${t("queue.interruptWithdraws")}` : t("queue.interruptBody")}
          confirmLabel={t("queue.interruptAction")}
          cancelLabel={t("common.cancel")}
          destructive
          busy={interrupting.busy}
          onConfirm={interrupt}
          onDismiss={() => {
            // The menu item that opened the dialog is gone with its menu.
            focusNext.current = { stays: () => controls.current.more.get(interrupting.id) };
            setInterrupting(null);
          }}
        />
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
          onDismiss={() => {
            // The menu item that opened the dialog is gone with its menu.
            if (narrow) focusNext.current = { stays: () => controls.current.edit.get(removing.id) };
            setRemoving(null);
          }}
        />
      ) : null}
    </>
  );
}

/** The card's own padding and border around its header. */
const CARD_EDGES = 2 * spacing.sm + 2;
