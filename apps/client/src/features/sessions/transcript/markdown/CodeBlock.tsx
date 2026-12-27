// A fenced or indented code block (#2377 FR-012, FR-013; contract: CodeBlock): mono text on the code
// surface, colored when `highlightable`, and a copy action that says whether the browser let it copy.
// The highlight runs once per (lang, text, closed): a finished fence is not re-highlighted while later
// chunks of its message stream in.
import React, { useMemo } from "react";
import { ScrollView, Text as Span, View } from "react-native";
import { useTheme, type MD3Theme } from "react-native-paper";
import { AppText } from "../../../../ui";
import { IconAction } from "../../../../ui/IconAction";
import { useCopyOutcome } from "../../../../ui/useCopyOutcome";
import { useT } from "../../../../i18n/IntlProvider";
import { shape, spacing } from "../../../../theme/tokens.generated";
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

/** The block's spans, or its plain text when it is not highlightable or the highlighter fails. */
function highlighted(lang: string | undefined, text: string, closed: boolean, theme: MD3Theme): React.ReactNode {
  if (!highlightable(lang, text, closed)) return text;
  try {
    return spans(highlight(lang, text).children, theme, "");
  } catch {
    // lowlight rethrows a grammar's internal error (e.g. highlight.js's loop guard): never fail the message.
    return text;
  }
}

export const CodeBlock = React.memo(function CodeBlock({ text, lang, closed }: CodeBlockProps) {
  const theme = useTheme();
  const t = useT();
  const { outcome, copy } = useCopyOutcome(text);
  const body = useMemo(() => highlighted(lang, text, closed, theme), [lang, text, closed, theme]);
  return (
    <View testID="md-code" accessibilityLabel={lang ? t("markdown.codeLanguage", { lang }) : undefined} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "flex-start", gap: spacing.xs }}>
        <ScrollView horizontal testID="md-code-surface" style={{ flex: 1, borderWidth: 1, borderColor: theme.colors.outlineVariant, borderRadius: shape.small, backgroundColor: theme.colors.surfaceVariant }} contentContainerStyle={{ padding: spacing.sm }}>
          <AppText testID="md-code-block" role="code" selectable>
            {body}
          </AppText>
        </ScrollView>
        <IconAction icon="content-copy" label={t("copy.action")} onPress={copy} compact testID="md-code-copy" />
      </View>
      {outcome === "idle" ? null : (
        <AppText role="caption" tone="muted" accessibilityRole="alert" testID="md-code-feedback">
          {t(outcome === "copied" ? "copy.copied" : "copy.failed")}
        </AppText>
      )}
    </View>
  );
});
