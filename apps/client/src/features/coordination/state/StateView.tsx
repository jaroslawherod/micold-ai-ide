// A coordinator's state area (#3160 US1): its files and the one that is open. A pane wide enough shows both side
// by side; a narrower one shows the list, then the file, and Back returns to the list.
import React, { useCallback, useState } from "react";
import { ScrollView, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useApi } from "../../../platform/api/ApiProvider";
import { useRead } from "../../../platform/api/useRead";
import { useT } from "../../../i18n/IntlProvider";
import { STATE_LIST_WIDTH, STATE_SIDE_MIN_PANE } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppListRow, EmptyState, ReadNote } from "../../../ui";
import { StateFile } from "./StateFile";

export function StateView({ coordinator, file, onOpen, onBack }: { coordinator: string; file: string | undefined; onOpen(path: string): void; onBack(): void }) {
  const t = useT();
  const { colors } = useTheme();
  const { orchestrator } = useApi();
  const files = useRead(useCallback(() => orchestrator.listStateFiles(coordinator), [orchestrator, coordinator]));
  // Unknown before the first layout: the list alone, which is right for either.
  const [width, setWidth] = useState(0);
  const beside = width >= STATE_SIDE_MIN_PANE;
  const title = t("state.title");
  const list = (
    <ScrollView
      testID="state-files"
      style={beside ? { flexGrow: 0, flexShrink: 0, width: STATE_LIST_WIDTH, borderEndWidth: 1, borderColor: colors.outlineVariant } : { flex: 1, minHeight: 0 }}
      contentContainerStyle={{ padding: spacing.md }}
    >
      <ReadNote read={files} name={title} testID="state-files" onRetry={files.reload} />
      {files.value?.map((f) => (
        <AppListRow key={f.path} testID={`state-file-${f.path}`} title={f.path} {...(f.editable ? {} : { subtitle: t("state.readOnlyFile") })} truncate="middle" selected={f.path === file} onPress={() => onOpen(f.path)} />
      ))}
    </ScrollView>
  );
  const open = file ? <StateFile key={file} coordinator={coordinator} path={file} /> : null;
  return (
    <View testID="desk-view" role="group" accessibilityLabel={title} onLayout={(e) => setWidth(e.nativeEvent.layout.width)} style={{ flex: 1, minHeight: 0, flexDirection: beside ? "row" : "column" }}>
      {beside ? (
        <>
          {list}
          <View style={{ flex: 1, minWidth: 0, minHeight: 0 }}>{open ?? <EmptyState testID="state-none" icon="file-document-outline" title={t("state.none")} />}</View>
        </>
      ) : open ? (
        <>
          <View style={{ alignItems: "flex-start", paddingHorizontal: spacing.md, paddingTop: spacing.sm }}>
            <AppButton label={t("state.files")} icon="arrow-left" testID="state-back" onPress={onBack} />
          </View>
          {open}
        </>
      ) : (
        list
      )}
    </View>
  );
}
