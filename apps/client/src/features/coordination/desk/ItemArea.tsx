// The phone's and the compact desk's first waiting item (#2989 FR-018): one card in a focusable region of its
// own that scrolls inside, so a long question leaves the composer in view. Its mark, "1 of 2", is outside the
// scrolled part and opens the whole list. A question someone else answered first follows the card until the
// user lets it go, and who answered it is said above the region. A line at the region's end says that it goes on below.
import React, { useRef, useState } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { DESK_ITEM_MIN_HEIGHT } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton, AppText } from "../../../ui";
import { answeredBy } from "../QuestionCard";
import { useWaitingCards, WaitingCard } from "./NeedsYou";

/** The most of the window's height the card may take. */
const MOST_OF_HEIGHT = 0.35;

/** Whether a scrolled region has more below what it shows. */
function useMoreBelow() {
  const at = useRef({ shown: 0, all: 0, y: 0 });
  const [more, setMore] = useState(false);
  const note = (part: Partial<typeof at.current>) => {
    at.current = { ...at.current, ...part };
    const { shown, all, y } = at.current;
    setMore(shown > 0 && all - shown - y > 1);
  };
  return { more, note };
}

export function ItemArea({ coordinator, onOpenAll, onOpenBoard }: { coordinator: string; onOpenAll(): void; onOpenBoard(): void }) {
  const t = useT();
  const { colors } = useTheme();
  const { height } = useWindowDimensions();
  const cards = useWaitingCards(coordinator);
  const { more, note } = useMoreBelow();
  const { count } = cards;
  const shown = [...cards.items.slice(0, 1), ...cards.kept];
  if (shown.length === 0) return null;
  // Behind a waiting card the kept one can be out of view, so who answered first is also said above.
  const waits = cards.items.length > 0;
  const first = waits ? cards.kept[0] : undefined;
  return (
    // It gives way before the chat does (Desk.tsx), so that the composer stays in view.
    <View style={{ flexShrink: 1000, minHeight: DESK_ITEM_MIN_HEIGHT, gap: spacing.xs, paddingHorizontal: spacing.md, paddingTop: spacing.xs }}>
      {waits ? (
        <View style={{ alignItems: "flex-start" }}>
          <AppButton
            testID="needs-you-position"
            label={`${t("coordinator.page.needsYou")} · ${t("desk.item.position", { count })}`}
            accessibilityLabel={t("desk.item.openAll", { count })}
            onPress={onOpenAll}
          />
        </View>
      ) : null}
      {first?.kind === "question" ? (
        <View accessibilityLiveRegion="polite">
          <AppText role="caption" tone="muted" testID="desk-answered-first" numberOfLines={2}>
            {answeredBy(t, first.question)}
          </AppText>
        </View>
      ) : null}
      <ScrollView
        testID="desk-item-area"
        role="region"
        accessibilityLabel={t("coordinator.page.needsYou")}
        tabIndex={0}
        scrollEventThrottle={16}
        onLayout={(e) => note({ shown: e.nativeEvent.layout.height })}
        onContentSizeChange={(_, all) => note({ all })}
        onScroll={(e) => note({ y: e.nativeEvent.contentOffset.y })}
        style={{ flexGrow: 0, flexShrink: 1, maxHeight: Math.round(height * MOST_OF_HEIGHT), borderBottomWidth: 1, borderColor: more ? colors.outlineVariant : "transparent" }}
        contentContainerStyle={{ gap: spacing.sm }}
      >
        {shown.map((item) => (
          <WaitingCard key={item.id} item={item} cards={cards} onOpenBoard={onOpenBoard} />
        ))}
      </ScrollView>
    </View>
  );
}
