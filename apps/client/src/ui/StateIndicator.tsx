// A session's state (FR-011): a glyph and the state's name, never colour alone. Working pulses,
// unless the person asked for reduced motion; then the state changes with no animation. On the web
// the pulse is a CSS animation: one driven by script rendered the page on every frame (#2370).
import React, { useEffect, useRef } from "react";
import { Animated, Platform, StyleSheet, Text as Span, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { assertNever, type SessionState } from "@micold/protocol";
import { useT } from "../i18n/IntlProvider";
import type { MessageId } from "../i18n/catalog";
import { useReducedMotion } from "../platform/reducedMotion";
import { spacing } from "../theme/tokens.generated";

const GLYPH: Record<SessionState, string> = { working: "●", waiting: "◆", idle: "○", error: "✕", stopped: "■" };

/** The message naming a state. */
export function stateLabel(state: SessionState): MessageId {
  switch (state) {
    case "working":
      return "state.working";
    case "waiting":
      return "state.waiting";
    case "idle":
      return "state.idle";
    case "error":
      return "state.error";
    case "stopped":
      return "state.stopped";
    default:
      return assertNever(state);
  }
}

// `animationKeyframes` is react-native-web's; a native build drives the pulse above instead.
const styles = StyleSheet.create({
  pulse: {
    animationKeyframes: { "0%": { opacity: 1 }, "50%": { opacity: 0.4 }, "100%": { opacity: 1 } },
    animationDuration: "1200ms",
    animationIterationCount: "infinite",
    animationTimingFunction: "ease-in-out",
  } as object,
});

export function StateIndicator({ state }: { state: SessionState }) {
  const t = useT();
  const theme = useTheme();
  const reduced = useReducedMotion();
  const opacity = useRef(new Animated.Value(1)).current;
  const pulse = state === "working" && !reduced;
  const web = Platform.OS === "web";
  // Animated flattens its style, which drops the keyframes: the web's glyph is a plain Text.
  const Glyph: React.ElementType = web ? Span : Animated.Text;
  useEffect(() => {
    opacity.setValue(1);
    if (!pulse || web) return;
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(opacity, { toValue: 0.4, duration: 600, useNativeDriver: false }),
        Animated.timing(opacity, { toValue: 1, duration: 600, useNativeDriver: false }),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [pulse, web, opacity]);
  const color = state === "error" ? theme.colors.error : state === "waiting" ? theme.colors.tertiary : theme.colors.onSurfaceVariant;
  return (
    <View testID="state-indicator" style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, flexShrink: 0 }}>
      <Glyph testID="state-glyph" importantForAccessibility="no" style={[{ color, width: 16, textAlign: "center" }, web ? pulse && styles.pulse : { opacity }]}>
        {GLYPH[state]}
      </Glyph>
      <Text testID="state-text" variant="labelMedium" numberOfLines={1} style={{ color }}>
        {t(stateLabel(state))}
      </Text>
    </View>
  );
}
