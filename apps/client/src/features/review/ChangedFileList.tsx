// A location's changed files (#2098, FR-007): status, added and removed counts, an untracked mark,
// a rename's old and new path, and a note for a binary or large file. The arrow keys move the
// selection, Enter picks the focused row; the full text of a row is in its accessible label.
import React, { useRef } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { ChangedFile } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { useFocusRing } from "../../platform/focusRing";
import { shape, spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui";
import { LIST_ROW_MIN_HEIGHT } from "../../ui/AppListRow";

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
  const ring = useFocusRing(theme.colors.primary, true);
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
      style={[{ flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingVertical: spacing.xs, paddingHorizontal: spacing.sm, minHeight: LIST_ROW_MIN_HEIGHT, borderRadius: shape.medium }, selected ? { backgroundColor: theme.colors.primaryContainer } : null, ring.style]}
    >
      <View style={{ flex: 1, minWidth: 0 }}>
        <AppText role="code" numberOfLines={1} ellipsizeMode="middle">
          {name}
        </AppText>
      </View>
      {marks.map((m) => (
        <AppText key={m} testID="changed-file-mark" role="caption" tone="muted">
          {m}
        </AppText>
      ))}
      {review ? (
        <AppText testID="changed-file-review" role="caption" tone={reviewed ? "accent" : "danger"}>
          {review}
        </AppText>
      ) : null}
      <AppText testID="changed-file-status" role="caption" tone="muted">
        {status}
      </AppText>
      <AppText testID="changed-file-counts" role="caption">
        {`+${file.added} -${file.removed}`}
      </AppText>
    </Pressable>
  );
}

export function ChangedFileList({ files, selected, onSelect, omitted = 0, reviewed }: ChangedFileListProps) {
  const t = useT();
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
        <View style={{ paddingHorizontal: spacing.sm }}>
          <AppText testID="changed-file-omitted" role="caption" tone="muted">
            {t("changes.omitted", { omitted })}
          </AppText>
        </View>
      ) : null}
    </View>
  );
}
