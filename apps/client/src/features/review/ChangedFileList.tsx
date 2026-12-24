// A location's changed files (#2098, FR-007): status, added and removed counts, an untracked mark,
// a rename's old and new path, and a note for a binary or large file. The arrow keys move the
// selection, Enter picks the focused row; the full text of a row is in its accessible label.
import React, { useRef } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { ChangedFile } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { useFocusRing } from "../../platform/focusRing";
import { spacing } from "../../theme/tokens.generated";

export interface ChangedFileListProps {
  files: readonly ChangedFile[];
  /** The selected file's path. */
  selected?: string;
  onSelect: (file: ChangedFile) => void;
  /** Changed files the daemon did not list. */
  omitted?: number;
  /** Reviewed files by path (#2061 M5f1): true while the mark is on the file's change now, false once it changed since. */
  reviewed?: ReadonlyMap<string, boolean>;
}

const STATUS = { added: "changes.status.added", modified: "changes.status.modified", deleted: "changes.status.deleted", renamed: "changes.status.renamed", mode_only: "changes.status.modeOnly" } as const satisfies Record<ChangedFile["status"], MessageId>;

// react-native's Role type lacks "listbox"; react-native-web passes it through to the DOM.
const LISTBOX = { role: "listbox" } as object;
type Focusable = { focus?: () => void };

function FileRow({ file, selected, tabStop, onSelect, rowRef, reviewed }: { file: ChangedFile; selected: boolean; tabStop: boolean; onSelect: (file: ChangedFile) => void; rowRef: (el: Focusable | null) => void; reviewed?: boolean }) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const status = t(STATUS[file.status]);
  const marks = [file.untracked ? t("changes.untracked") : null, file.binary ? t("changes.binary") : null, file.large ? t("changes.large") : null].filter((m): m is string => m !== null);
  const review = reviewed === undefined ? undefined : t(reviewed ? "review.marks.reviewed" : "review.marks.changedSince");
  const name = file.from ? t("changes.renamedFrom", { from: file.from, path: file.path }) : file.path;
  return (
    <Pressable
      testID="changed-file"
      ref={rowRef as React.Ref<never>}
      role="option"
      tabIndex={tabStop ? 0 : -1}
      accessibilityLabel={[t("changes.fileRow", { path: name, status, added: file.added, removed: file.removed }), ...marks, ...(review ? [review] : [])].join(", ")}
      accessibilityState={{ selected }}
      aria-selected={selected}
      focusable
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      onPress={() => onSelect(file)}
      onKeyDown={(e: { nativeEvent: { key: string }; preventDefault?: () => void }) => {
        if (e.nativeEvent.key === "Enter" || e.nativeEvent.key === " ") {
          e.preventDefault?.();
          onSelect(file);
        }
      }}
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
      {review ? (
        <Text testID="changed-file-review" variant="labelSmall" style={{ color: reviewed ? theme.colors.primary : theme.colors.error, flexShrink: 0 }}>
          {review}
        </Text>
      ) : null}
      <Text testID="changed-file-status" variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant, flexShrink: 0 }}>
        {status}
      </Text>
      <Text testID="changed-file-counts" variant="labelSmall" style={{ flexShrink: 0 }}>
        {`+${file.added} -${file.removed}`}
      </Text>
    </Pressable>
  );
}

export function ChangedFileList({ files, selected, onSelect, omitted = 0, reviewed }: ChangedFileListProps) {
  const t = useT();
  const theme = useTheme();
  const onKeyDown = (e: { nativeEvent: { key: string }; preventDefault?: () => void }) => {
    const by = e.nativeEvent.key === "ArrowDown" ? 1 : e.nativeEvent.key === "ArrowUp" ? -1 : 0;
    if (by === 0 || files.length === 0) return;
    e.preventDefault?.();
    const at = files.findIndex((f) => f.path === selected);
    const next = files[Math.min(files.length - 1, Math.max(0, at < 0 ? (by === 1 ? 0 : files.length - 1) : at + by))]!;
    if (next.path !== selected) onSelect(next);
    rows.current.get(next.path)?.focus?.();
  };
  const rows = useRef(new Map<string, Focusable>());
  // Roving tabindex: the selected row (else the first) is the one tab stop.
  const stop = files.some((f) => f.path === selected) ? selected : files[0]?.path;
  return (
    <View testID="changed-file-list" accessibilityLabel={t("changes.listLabel")} {...LISTBOX} onKeyDown={onKeyDown} style={{ gap: spacing.xs }}>
      {files.map((f) => (
        <FileRow
          key={f.path}
          file={f}
          selected={f.path === selected}
          tabStop={f.path === stop}
          onSelect={onSelect}
          reviewed={reviewed?.get(f.path)}
          rowRef={(el) => {
            if (el) rows.current.set(f.path, el);
            else rows.current.delete(f.path);
          }}
        />
      ))}
      {omitted > 0 ? (
        <Text testID="changed-file-omitted" variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant, paddingHorizontal: spacing.sm }}>
          {t("changes.omitted", { omitted })}
        </Text>
      ) : null}
    </View>
  );
}
