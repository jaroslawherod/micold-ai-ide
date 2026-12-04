// The composer's large editor (#2061 M6b T233): a modal copy of the draft in a tall field. Done, or
// Ctrl/Cmd+Enter, hands the text back; Cancel, or Escape, drops the copy. Text only: the composer keeps
// its pictures (plan.md *M6b design*).
import React, { useState } from "react";
import { Button, Dialog, Portal, Text, TextInput } from "react-native-paper";
import type { TextInputKeyPressEvent } from "react-native";
import { useT } from "../../i18n/IntlProvider";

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
    } else if (key === "Escape") {
      e.preventDefault?.();
      onCancel();
    }
  };
  return (
    <Portal>
      <Dialog visible onDismiss={onCancel} testID="large-editor" style={{ width: "100%", maxWidth: 900, alignSelf: "center" }}>
        <Dialog.Title>{t("editor.title")}</Dialog.Title>
        <Dialog.Content>
          <TextInput
            testID="large-editor-input"
            mode="outlined"
            multiline
            numberOfLines={16}
            label={t("editor.field")}
            accessibilityLabel={t("editor.field")}
            value={text}
            onChangeText={setText}
            onKeyPress={onKeyPress}
            autoFocus
          />
          <Text variant="bodySmall">{t("editor.hint")}</Text>
        </Dialog.Content>
        <Dialog.Actions>
          <Button testID="large-editor-cancel" onPress={onCancel} accessibilityLabel={t("common.cancel")}>
            {t("common.cancel")}
          </Button>
          <Button testID="large-editor-done" mode="contained" onPress={() => onDone(text)} accessibilityLabel={t("editor.done")}>
            {t("editor.done")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
