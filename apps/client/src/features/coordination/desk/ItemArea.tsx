// The phone's and the compact desk's first waiting item (#2989 FR-018): one card in a focusable region of its
// own that scrolls inside, so a long question leaves the composer in view. Its mark, "1 of 2", is outside the
// scrolled part and opens the whole list.
import React from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { useT } from "../../../i18n/IntlProvider";
import { DESK_ITEM_MIN_HEIGHT } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton } from "../../../ui";
import { useWaitingCards, WaitingCard } from "./NeedsYou";

/** The most of the window's height the card may take. */
const MOST_OF_HEIGHT = 0.35;

export function ItemArea({ coordinator, onOpenAll, onOpenBoard }: { coordinator: string; onOpenAll(): void; onOpenBoard(): void }) {
  const t = useT();
  const { height } = useWindowDimensions();
  const cards = useWaitingCards(coordinator);
  const [first] = cards.items;
  if (!first) return null;
  const count = cards.items.length;
  return (
    // It gives way before the chat does (Desk.tsx), so that the composer stays in view.
    <View style={{ flexShrink: 1000, minHeight: DESK_ITEM_MIN_HEIGHT, gap: spacing.xs, paddingHorizontal: spacing.md, paddingTop: spacing.xs }}>
      <View style={{ alignItems: "flex-start" }}>
        <AppButton
          testID="needs-you-position"
          label={`${t("coordinator.page.needsYou")} · ${t("desk.item.position", { count })}`}
          accessibilityLabel={t("desk.item.openAll", { count })}
          onPress={onOpenAll}
        />
      </View>
      <ScrollView testID="desk-item-area" role="region" accessibilityLabel={t("coordinator.page.needsYou")} tabIndex={0} style={{ flexGrow: 0, flexShrink: 1, maxHeight: Math.round(height * MOST_OF_HEIGHT) }}>
        <WaitingCard key={first.id} item={first} cards={cards} onOpenBoard={onOpenBoard} />
      </ScrollView>
    </View>
  );
}
