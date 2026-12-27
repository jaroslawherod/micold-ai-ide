// The kit's state mark (#2989 R10, R-COLOR-4): a glyph and the state's word in one tone, never colour
// alone. It may pulse, unless the person asked for reduced motion. On the web the pulse is a CSS
// animation: one driven by script rendered the page on every frame (#2370).
import React, { useEffect, useRef } from "react";
import { Animated, Platform, StyleSheet, Text as Span, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useReducedMotion } from "../platform/reducedMotion";
import type { AppTheme } from "../theme/buildTheme";
import { spacing } from "../theme/tokens.generated";

export type StateTone = "muted" | "attention" | "success" | "error";

export interface StateMarkProps {
  glyph: string;
  /** The state in words, translated. */
  label: string;
  tone: StateTone;
  pulse?: boolean;
  testID?: string;
  /** The word's own test id. */
  textTestID?: string;
  /** The glyph alone, the word kept as its accessible name: a phone's top bar (3069 FR-012). */
  glyphOnly?: boolean;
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

export function StateMark({ glyph, label, tone, pulse: asked = false, testID, textTestID = "state-text", glyphOnly = false }: StateMarkProps) {
  const theme = useTheme<AppTheme>();
  const reduced = useReducedMotion();
  const opacity = useRef(new Animated.Value(1)).current;
  const pulse = asked && !reduced;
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
  const color = { muted: theme.colors.onSurfaceVariant, attention: theme.colors.tertiary, success: theme.extraColors.success, error: theme.colors.error }[tone];
  const mark = (
    <Glyph testID="state-glyph" importantForAccessibility="no" style={[{ color, width: 16, textAlign: "center" }, web ? pulse && styles.pulse : { opacity }]}>
      {glyph}
    </Glyph>
  );
  return (
    <View testID={testID} style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs, flexShrink: 0 }}>
      {glyphOnly ? (
        // The word's test id stays, on what is named by the word.
        <View testID={textTestID} accessible role="img" accessibilityLabel={label}>
          {mark}
        </View>
      ) : (
        <>
          {mark}
          <Text testID={textTestID} variant="labelMedium" numberOfLines={1} style={{ color }}>
            {label}
          </Text>
        </>
      )}
    </View>
  );
}
