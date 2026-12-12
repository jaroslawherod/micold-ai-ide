// A fenced or indented code block (#2377 FR-012, FR-013; contract: CodeBlock): mono text on the code
// surface, colored when `highlightable`, and a copy action that says whether the browser let it copy.
// The highlight runs once per (lang, text, closed): a finished fence is not re-highlighted while later
// chunks of its message stream in. It runs in a timer after mount, not during the render, so a long
// transcript shows its text first and is colored right after (research R7, SC-005).
import React, { useEffect, useState } from "react";
import { ScrollView, Text as Span, View } from "react-native";
import { Text, useTheme, type MD3Theme } from "react-native-paper";
import { IconAction } from "../IconAction";
import { useCopyOutcome } from "../useCopyOutcome";
import { useT } from "../../i18n/IntlProvider";
import { monoFamily } from "../../platform/fonts";
import { shape, spacing } from "../../theme/tokens.generated";
import { classStyle, highlight, highlightable, type HastRoot } from "./highlight";

export interface CodeBlockProps {
  text: string;
  lang?: string;
  /** The closing fence has arrived (always true for indented code). */
  closed: boolean;
}

type HastChild = HastRoot["children"][number];

/**
 * Hast nodes as nested Text: an element becomes a styled span, text its string; nothing else exists.
 * Spans are React Native's Text, which inherits the block's mono font and `onSurface`; Paper's would
 * reset both.
 */
function spans(children: readonly HastChild[], theme: MD3Theme, prefix: string): React.ReactNode[] {
  return children.map((node, i) => {
    if (node.type === "text") return node.value;
    if (node.type !== "element") return null;
    const key = `${prefix}${i}`;
    const className = Array.isArray(node.properties.className) ? node.properties.className : [];
    return (
      <Span key={key} style={classStyle(className, theme)}>
        {spans(node.children, theme, `${key}.`)}
      </Span>
    );
  });
}

/** The block's spans, or its plain text when the highlighter fails. */
function highlighted(lang: string, text: string, theme: MD3Theme): React.ReactNode {
  try {
    return spans(highlight(lang, text).children, theme, "");
  } catch {
    // lowlight rethrows a grammar's internal error (e.g. highlight.js's loop guard): never fail the message.
    return text;
  }
}

interface Highlighted {
  lang: string;
  text: string;
  theme: MD3Theme;
  body: React.ReactNode;
}

/**
 * The block's body: plain text until the highlight, scheduled with `setTimeout(…, 0)` once the block
 * is shown, has colored it. Kept while `lang`, `text` and `theme` stay the same, so it runs once
 * per closed fence (SC-007); a timer still pending is cleared on a change and on unmount.
 */
function useHighlighted(lang: string | undefined, text: string, closed: boolean, theme: MD3Theme): React.ReactNode {
  const on = highlightable(lang, text, closed);
  const [done, setDone] = useState<Highlighted | null>(null);
  useEffect(() => {
    if (!on || !lang) return;
    const timer = setTimeout(() => setDone({ lang, text, theme, body: highlighted(lang, text, theme) }), 0);
    return () => clearTimeout(timer);
  }, [on, lang, text, theme]);
  return on && done && done.lang === lang && done.text === text && done.theme === theme ? done.body : text;
}

export const CodeBlock = React.memo(function CodeBlock({ text, lang, closed }: CodeBlockProps) {
  const theme = useTheme();
  const t = useT();
  const { outcome, copy } = useCopyOutcome(text);
  const body = useHighlighted(lang, text, closed, theme);
  return (
    <View testID="md-code" accessibilityLabel={lang ? t("markdown.codeLanguage", { lang }) : undefined} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.xs }}>
        <ScrollView horizontal style={{ flex: 1, borderRadius: shape.small }}>
          <Text testID="md-code-block" selectable style={{ fontFamily: monoFamily, color: theme.colors.onSurface, backgroundColor: theme.colors.surfaceVariant, padding: spacing.sm }}>
            {body}
          </Text>
        </ScrollView>
        <IconAction icon="content-copy" label={t("copy.action")} onPress={copy} compact testID="md-code-copy" />
      </View>
      {outcome === "idle" ? null : (
        <Text variant="labelSmall" accessibilityRole="alert" testID="md-code-feedback" style={{ color: theme.colors.onSurfaceVariant }}>
          {t(outcome === "copied" ? "copy.copied" : "copy.failed")}
        </Text>
      )}
    </View>
  );
});
