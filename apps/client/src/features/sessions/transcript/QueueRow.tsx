// One waiting message of the queue card (#3001, #3218): its text, what is to say about it, and for one who may
// write its controls. A narrow card keeps Send now on the row and puts the others in a menu.
import React from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { QueuedView } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import type { AppTheme } from "../../../theme/buildTheme";
import { spacing } from "../../../theme/tokens.generated";
import { AppListRow, AppText } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { IconAction } from "../../../ui/IconAction";
import { OverflowMenu, type OverflowMenuItem } from "../../../ui/OverflowMenu";
import { oneLine } from "./toolCards";

/** How much of a message its buttons' names carry. */
const NAME_LENGTH = 40;
export const shortName = (text: string): string => (text.length > NAME_LENGTH ? `${text.slice(0, NAME_LENGTH)}…` : text);
/** The menu item of Interrupt and send now: last, in words and in the colour of what destroys. */
export const interruptItem = (label: string, onPress: () => void): OverflowMenuItem => ({ id: "queue-interrupt", icon: "stop-circle-outline", label, onPress, destructive: true });
/** The mark of a caption line. */
const MARK_SIZE = 16;

export type Focusable = { focus?: () => void; querySelector?: (selector: string) => Focusable | null };
/** The controls that take the focus: Send now, the edit or the menu that holds it, and the menu. */
export type RowControl = "send" | "edit" | "more";

export interface QueueRowProps {
  message: QueuedView;
  narrow: boolean;
  /** Its controls are shown. */
  mayChange: boolean;
  /** Its controls can be pressed. */
  enabled: boolean;
  /** Send now is offered. */
  sends: boolean;
  /** It is on its way back to the prompt. */
  beingTaken: boolean;
  /** It is a slash command while a turn is open. */
  betweenTurns: boolean;
  /** Another message is edited. */
  editBusy: boolean;
  /** Why it cannot be taken back now. */
  takeBlocked: string | undefined;
  register(control: RowControl, node: Focusable | null): void;
  onSend(): void;
  onEdit(): void;
  onTakeBack(): void;
  onRemove(): void;
  /** Interrupt and send now, where it is offered. */
  onInterrupt: (() => void) | undefined;
}

export function QueueRow({ message, narrow, mayChange, enabled, sends, beingTaken, betweenTurns, editBusy, takeBlocked, register, onSend, onEdit, onTakeBack, onRemove, onInterrupt }: QueueRowProps) {
  const t = useT();
  const { extraColors } = useTheme<AppTheme>();
  const text = oneLine(message.text) || t("queue.pictureOnly");
  const name = shortName(text);
  const at = (control: RowControl) => (node: unknown) => register(control, node as Focusable | null);
  const others = [
    { id: "queue-edit-open", icon: "pencil-outline", label: t("queue.edit", { text: name }), reason: editBusy ? t("queue.editBusy") : undefined, onPress: onEdit },
    { id: "queue-take-back", icon: "undo-variant", label: t("queue.takeBack", { text: name }), reason: takeBlocked, onPress: onTakeBack },
    { id: "queue-remove-open", icon: "trash-can-outline", label: t("queue.remove", { text: name }), reason: undefined, onPress: onRemove, destructive: true },
  ];
  const interrupt = onInterrupt ? [{ ...interruptItem(t("queue.interrupt"), onInterrupt), disabled: beingTaken }] : [];
  const more = (items: readonly OverflowMenuItem[]) => (
    <View ref={at("more")}>
      <OverflowMenu testID="queue-more" label={t("queue.more", { text: name })} disabled={!enabled} items={items} />
    </View>
  );
  return (
    <AppListRow
      testID="queue-row"
      title={text}
      {...(message.pictures.length > 0 ? { subtitle: message.pictures.map((p) => p.name).join(", ") } : {})}
      meta={
        <>
          {message.unsure ? (
            <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
              <AppIcon testID="queue-unsure" name="alert-outline" size={MARK_SIZE} color={extraColors.warning} />
              <View style={{ flexShrink: 1 }}>
                <AppText role="caption" tone="muted">
                  {t("queue.unsure")}
                </AppText>
              </View>
            </View>
          ) : null}
          {betweenTurns ? (
            <AppText role="caption" tone="muted">
              {t("queue.betweenTurns")}
            </AppText>
          ) : null}
        </>
      }
      trailing={
        mayChange ? (
          <View style={{ flexDirection: "row" }}>
            {sends ? <IconAction ref={at("send")} testID="queue-send-now" icon="send-outline" label={t("queue.sendNow", { text: name })} disabled={!enabled || beingTaken} onPress={onSend} /> : null}
            {narrow ? (
              // The menu holds the edit here: the focus that would go to the edit goes to it.
              <View ref={at("edit")}>{more([...others.map(({ reason, ...item }) => ({ ...item, disabled: reason !== undefined, ...(reason ? { disabledReason: reason } : {}) })), ...interrupt.map((item) => ({ ...item, divider: true }))])}</View>
            ) : (
              <>
                {others.map(({ id, icon, label, reason, onPress }, i) => (
                  <IconAction key={id} {...(i === 0 ? { ref: at("edit") } : {})} testID={id} icon={icon} label={label} disabled={!enabled || reason !== undefined} {...(reason ? { disabledReason: reason } : {})} onPress={onPress} />
                ))}
                {interrupt.length > 0 ? more(interrupt) : null}
              </>
            )}
          </View>
        ) : undefined
      }
    />
  );
}
