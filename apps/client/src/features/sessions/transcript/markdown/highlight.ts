// Syntax highlighting of code blocks (#2377 FR-013, research R2 and R3). `lowlight` returns a hast
// tree (plain data), which CodeBlock renders as nested Text: no HTML string exists at any point. Only
// the 14 grammars below are bundled, each imported on its own, never highlight.js's `common` set.
import { createLowlight } from "lowlight";
import bash from "highlight.js/lib/languages/bash";
import css from "highlight.js/lib/languages/css";
import diff from "highlight.js/lib/languages/diff";
import go from "highlight.js/lib/languages/go";
import ini from "highlight.js/lib/languages/ini";
import javascript from "highlight.js/lib/languages/javascript";
import json from "highlight.js/lib/languages/json";
import markdown from "highlight.js/lib/languages/markdown";
import python from "highlight.js/lib/languages/python";
import rust from "highlight.js/lib/languages/rust";
import sql from "highlight.js/lib/languages/sql";
import typescript from "highlight.js/lib/languages/typescript";
import xml from "highlight.js/lib/languages/xml";
import yaml from "highlight.js/lib/languages/yaml";
import type { MD3Theme } from "react-native-paper";
import type { TextStyle } from "react-native";
import type { AppTheme } from "../../../../theme/buildTheme";

/** The longest block, in UTF-16 code units, that is highlighted (research R3). */
export const HIGHLIGHT_MAX_CHARS = 20_000;

const lowlight = createLowlight({ bash, css, diff, go, ini, javascript, json, markdown, python, rust, sql, typescript, xml, yaml });
// The aliases of research R2, registered by name so none depends on a grammar's own alias list. The
// grammars' own aliases (`golang`, `jsonc`, `mjs`, `xhtml`, ...) stay registered too.
lowlight.registerAlias({
  bash: ["sh", "shell", "zsh"],
  typescript: ["ts", "tsx"],
  javascript: ["js", "jsx"],
  rust: ["rs"],
  python: ["py"],
  yaml: ["yml"],
  ini: ["toml"],
  diff: ["patch"],
  xml: ["html", "svg"],
  markdown: ["md"],
});

export type HastRoot = ReturnType<typeof lowlight.highlight>;

/** A block is highlighted only when its fence is closed, its language registered and it is small enough. */
export function highlightable(lang: string | undefined, text: string, closed: boolean): lang is string {
  return closed && !!lang && text.length <= HIGHLIGHT_MAX_CHARS && lowlight.registered(lang);
}

/** The hast tree of `text`; call only when `highlightable`. */
export function highlight(lang: string, text: string): HastRoot {
  return lowlight.highlight(lang, text);
}

/**
 * The text style of a highlight.js class list (plan, *Design notes*): theme foreground roles only
 * (`diffAdded`/`diffRemoved` are fills, unreadable as text). `undefined` for an unmapped class, so
 * the span inherits the block's `onSurface`.
 */
export function classStyle(classNames: readonly unknown[], theme: MD3Theme): TextStyle | undefined {
  const { colors } = theme;
  for (const name of classNames) {
    switch (name) {
      case "hljs-keyword":
        return { color: colors.primary };
      case "hljs-string":
      case "hljs-title":
      case "hljs-type":
      case "hljs-built_in":
        return { color: colors.tertiary };
      case "hljs-comment":
        return { color: colors.onSurfaceVariant, fontStyle: "italic" };
      case "hljs-number":
      case "hljs-literal":
        return { color: colors.secondary };
      case "hljs-addition":
        return { color: (theme as AppTheme).extraColors.success };
      case "hljs-deletion":
        return { color: colors.error };
    }
  }
  return undefined;
}
