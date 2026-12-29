// What leads elsewhere from the total (contracts/ui.md *Address and ways in*, *Content* 3): what stands
// beside it and is not part of it, and the coordinator that handed out a task, also a removed one.
import type { TokenSubject, TokenUseView } from "@micold/protocol";
import React from "react";
import { View } from "react-native";
import { AppText } from "../../../ui";
import { TextLink } from "../../../ui/TextLink";
import { useTranslator } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { formatTokens } from "./format";

const rowStyle = { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm } as const;

export function Beside({ view, onOpen, onShowTasks }: { view: TokenUseView; onOpen(subject: TokenSubject): void; onShowTasks(): void }) {
  const { locale, t } = useTranslator();
  const kind = view.subject.kind;
  const coordinators = view.coordinators.map((c) => (
    <TextLink key={c.id} label={c.name ?? t("tokenUse.removedCoordinator")} href={`/token-use?of=coordinator&id=${encodeURIComponent(c.id)}`} onPress={() => onOpen({ kind: "coordinator", id: c.id })} />
  ));
  if (kind === "task") {
    return coordinators.length ? (
      <View testID="token-use-handed-by" style={rowStyle}>
        <AppText>{t("tokenUse.handedBy")}</AppText>
        {coordinators}
      </View>
    ) : null;
  }
  if (!view.beside) return null;
  const tokens = formatTokens(locale, view.beside.total).shown;
  return (
    <View testID="token-use-beside" style={rowStyle}>
      <AppText>{t(kind === "project" ? "tokenUse.besideProject" : "tokenUse.besideCoordinator", { tokens })}</AppText>
      {kind === "project" ? coordinators : <TextLink label={t("tokenUse.showThem")} href="#token-use-handed-out" onPress={onShowTasks} />}
    </View>
  );
}
