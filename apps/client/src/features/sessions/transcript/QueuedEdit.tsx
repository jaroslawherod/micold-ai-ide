// The form of a waiting message in its row's place (#3001 US2): its text, its pictures to drop, Save and
// Cancel. A message that was sent or removed meanwhile leaves the text to copy and only Discard.
import React from "react";
import { View } from "react-native";
import type { SessionCommand } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppTextField } from "../../../ui";
import { PictureChips } from "./PictureChips";
import { menuCommands } from "./commands";
import { editBlock, type QueueEdit } from "./queue";

const FIELD_MAX_HEIGHT = 160;

export interface QueuedEditProps {
  edit: QueueEdit;
  /** False while nothing can be saved: disconnected, or the queue is not known. */
  enabled: boolean;
  onChange(next: QueueEdit): void;
  onSave(): void;
  onClose(): void;
  /** The session's own command list (#2351): it says which commands need the terminal. */
  commands?: readonly SessionCommand[] | null;
}

export function QueuedEdit({ edit, enabled, onChange, onSave, onClose, commands = null }: QueuedEditProps) {
  const t = useT();
  const gone = edit.phase === "gone";
  const saving = edit.phase === "saving";
  const block = gone ? null : editBlock(edit, menuCommands(commands));
  const why = block?.why === "empty" ? t("queue.editEmpty") : block ? t("commands.refused", { name: block.command.name, why: block.command.terminalOnly ? t(block.command.terminalOnly) : "" }) : undefined;
  // The chips show what stays; a drop is found again among all the pictures the edit began with.
  const kept = edit.pictures.flatMap((name, index) => (edit.kept[index] ? [{ name, index }] : []));
  const drop = (at: number) => onChange({ ...edit, kept: edit.kept.map((k, i) => k && i !== kept[at]?.index) });
  return (
    <View testID="queue-edit" style={{ gap: spacing.sm, paddingVertical: spacing.xs }}>
      {gone ? <AppBanner tone="warning" testID="queue-edit-gone" text={t("queue.editGone")} /> : null}
      {edit.failure ? <AppBanner tone="error" testID="queue-edit-failure" text={`${t("queue.editFailed")} ${t(edit.failure)}`} /> : null}
      <AppTextField testID="queue-edit-text" label={t("queue.editLabel")} multiline autoFocus maxHeight={FIELD_MAX_HEIGHT} readOnly={gone || saving} value={edit.text} onChangeText={(text) => onChange({ ...edit, text })} {...(why ? { error: why } : {})} />
      {gone ? null : <PictureChips testID="queue-edit-pictures" chipTestID="queue-edit-picture" names={kept.map((k) => k.name)} onDrop={drop} disabled={saving} />}
      <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
        {gone ? (
          <AppButton testID="queue-edit-discard" label={t("queue.editDiscard")} onPress={onClose} />
        ) : (
          <>
            <AppButton testID="queue-edit-cancel" label={t("common.cancel")} disabled={saving} onPress={onClose} />
            <AppButton testID="queue-edit-save" emphasis="tonal" label={t("settings.save")} loading={saving} disabled={!enabled || block !== null} onPress={onSave} />
          </>
        )}
      </View>
    </View>
  );
}
