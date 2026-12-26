// The composer's large editor (#2061 M6b T233): a modal copy of the draft in a tall field. Done, or
// Ctrl/Cmd+Enter, hands the text back; Cancel, or Escape (AppDialog), drops the copy. Text only: the composer keeps
// its pictures (plan.md *M6b design*).
import React, { useState } from "react";
import { View, type TextInputKeyPressEvent } from "react-native";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppDialog, AppText, AppTextField } from "../../../ui";
import { useT } from "../../../i18n/IntlProvider";

type KeyPress = TextInputKeyPressEvent & { nativeEvent: { ctrlKey?: boolean; metaKey?: boolean }; preventDefault?(): void };

export interface LargeEditorProps {
  /** The draft the editor starts from. */
  initial: string;
  onDone(text: string): void;
  onCancel(): void;
}

export function LargeEditor({ initial, onDone, onCancel }: LargeEditorProps) {
  const t = useT();
  const [text, setText] = useState(initial);
  const onKeyPress = (e: KeyPress) => {
    const { key, ctrlKey, metaKey } = e.nativeEvent;
    if (key === "Enter" && (ctrlKey || metaKey)) {
      e.preventDefault?.();
      onDone(text);
    }
  };
  return (
    <AppDialog
      visible
      size="wide"
      onDismiss={onCancel}
      testID="large-editor"
      title={t("editor.title")}
      actions={
        <>
          <AppButton testID="large-editor-cancel" label={t("common.cancel")} onPress={onCancel} />
          <AppButton testID="large-editor-done" emphasis="primary" label={t("editor.done")} onPress={() => onDone(text)} />
        </>
      }
    >
      <View style={{ gap: spacing.sm, paddingBottom: spacing.md }}>
        <AppTextField testID="large-editor-input" multiline numberOfLines={16} label={t("editor.field")} value={text} onChangeText={setText} onKeyPress={onKeyPress} autoFocus />
        <AppText role="caption" tone="muted">
          {t("editor.hint")}
        </AppText>
      </View>
    </AppDialog>
  );
}
