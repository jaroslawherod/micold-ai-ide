// A fenced or indented code block (#2377 FR-012, FR-013; contract: CodeBlock): mono text on the code
// surface, colored when `highlightable`, and a copy action that says whether the browser let it copy.
// The highlight runs once per (lang, text, closed): a finished fence is not re-highlighted while later
// chunks of its message stream in.
import React, { useMemo, useState } from "react";
import { ScrollView, Text as Span, View } from "react-native";
import { Text, useTheme, type MD3Theme } from "react-native-paper";
import { IconAction } from "../IconAction";
import { useT } from "../../i18n/IntlProvider";
import { copyText } from "../../platform/clipboard";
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

type Outcome = "idle" | "copied" | "failed";

export const CodeBlock = React.memo(function CodeBlock({ text, lang, closed }: CodeBlockProps) {
  const theme = useTheme();
  const t = useT();
  const [outcome, setOutcome] = useState<Outcome>("idle");
  const body = useMemo(() => (highlightable(lang, text, closed) ? spans(highlight(lang, text).children, theme, "") : text), [lang, text, closed, theme]);
  const copy = () => {
    copyText(text).then((ok) => setOutcome(ok ? "copied" : "failed"));
  };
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
