// A location's changed files (#2098, FR-007): status, added and removed counts, an untracked mark,
// a rename's old and new path, and a note for a binary or large file. The arrow keys move the
// selection, Enter picks the focused row; the full text of a row is in its accessible label.
import React from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { ChangedFile } from "@micold/protocol";
import type { MessageId } from "../i18n/catalog";
import { useT } from "../i18n/IntlProvider";
import { useFocusRing } from "../platform/focusRing";
import { spacing } from "../theme/tokens.generated";

export interface ChangedFileListProps {
  files: readonly ChangedFile[];
  /** The selected file's path. */
  selected?: string;
  onSelect: (file: ChangedFile) => void;
  /** Changed files the daemon did not list. */
  omitted?: number;
}

const STATUS = { added: "changes.status.added", modified: "changes.status.modified", deleted: "changes.status.deleted", renamed: "changes.status.renamed", mode_only: "changes.status.modeOnly" } as const satisfies Record<ChangedFile["status"], MessageId>;

function FileRow({ file, selected, onSelect }: { file: ChangedFile; selected: boolean; onSelect: (file: ChangedFile) => void }) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const status = t(STATUS[file.status]);
  const marks = [file.untracked ? t("changes.untracked") : null, file.binary ? t("changes.binary") : null, file.large ? t("changes.large") : null].filter((m): m is string => m !== null);
  const name = file.from ? t("changes.renamedFrom", { from: file.from, path: file.path }) : file.path;
  return (
    <Pressable
      testID="changed-file"
      accessibilityRole="button"
      accessibilityLabel={`${t("changes.fileRow", { path: name, status, added: file.added, removed: file.removed })}${marks.length ? `, ${marks.join(", ")}` : ""}`}
      accessibilityState={{ selected }}
      focusable
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={() => onSelect(file)}
      style={[{ flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingVertical: spacing.xs, paddingHorizontal: spacing.sm, borderRadius: 8 }, selected ? { backgroundColor: theme.colors.secondaryContainer } : null, ring.style]}
    >
      <Text variant="bodySmall" numberOfLines={1} ellipsizeMode="middle" style={{ flex: 1, minWidth: 0 }}>
        {name}
      </Text>
      {marks.map((m) => (
        <Text key={m} testID="changed-file-mark" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
          {m}
        </Text>
      ))}
      <Text testID="changed-file-status" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
        {status}
      </Text>
      <Text testID="changed-file-counts" variant="labelSmall" style={{ flexShrink: 0 }}>
        {`+${file.added} -${file.removed}`}
      </Text>
    </Pressable>
  );
}

export function ChangedFileList({ files, selected, onSelect, omitted = 0 }: ChangedFileListProps) {
  const t = useT();
  const theme = useTheme();
  const onKeyDown = (e: { nativeEvent: { key: string }; preventDefault?: () => void }) => {
    const by = e.nativeEvent.key === "ArrowDown" ? 1 : e.nativeEvent.key === "ArrowUp" ? -1 : 0;
    if (by === 0 || files.length === 0) return;
    e.preventDefault?.();
    const at = files.findIndex((f) => f.path === selected);
    const next = files[Math.min(files.length - 1, Math.max(0, at < 0 ? (by === 1 ? 0 : files.length - 1) : at + by))]!;
    if (next.path !== selected) onSelect(next);
  };
  return (
    <View testID="changed-file-list" accessibilityLabel={t("changes.listLabel")} role="list" onKeyDown={onKeyDown} style={{ gap: spacing.xs }}>
      {files.map((f) => (
        <FileRow key={f.path} file={f} selected={f.path === selected} onSelect={onSelect} />
      ))}
      {omitted > 0 ? (
        <Text testID="changed-file-omitted" variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant, paddingHorizontal: spacing.sm }}>
          {t("changes.omitted", { omitted })}
        </Text>
      ) : null}
    </View>
  );
}
