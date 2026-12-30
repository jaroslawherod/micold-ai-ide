// A save that was refused because the text changed meanwhile (#3160 FR-004): the draft stays in its field, and
// the user takes the other text or puts theirs over it. Both ways lose something, so both ask first.
import React, { useState } from "react";
import { View } from "react-native";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton } from "../../../ui";
import { ConfirmDialog } from "../../../ui/ConfirmDialog";

export function ConflictNotice({ text, onReload, onOverwrite, testID }: { text: string; onReload(): void; onOverwrite?: (() => void) | undefined; testID: string }) {
  const t = useT();
  const [asking, setAsking] = useState<"reload" | "overwrite" | null>(null);
  const confirm = () => {
    setAsking(null);
    if (asking === "reload") onReload();
    else onOverwrite?.();
  };
  return (
    <View style={{ gap: spacing.sm }}>
      <AppBanner tone="warning" testID={testID} text={text} />
      <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
        <AppButton label={t("state.conflict.reload")} testID={`${testID}-reload`} onPress={() => setAsking("reload")} />
        {onOverwrite ? <AppButton label={t("state.conflict.overwrite")} emphasis="tonal" testID={`${testID}-overwrite`} onPress={() => setAsking("overwrite")} /> : null}
      </View>
      {asking ? (
        <ConfirmDialog
          title={t(asking === "reload" ? "state.conflict.reload" : "state.conflict.overwrite")}
          body={t(asking === "reload" ? "state.conflict.reloadBody" : "state.conflict.overwriteBody")}
          confirmLabel={t(asking === "reload" ? "state.conflict.reload" : "state.conflict.overwrite")}
          cancelLabel={t("common.cancel")}
          destructive
          onConfirm={confirm}
          onDismiss={() => setAsking(null)}
          testID={`${testID}-confirm`}
        />
      ) : null}
    </View>
  );
}
