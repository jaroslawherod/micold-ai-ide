// Lint for the web client (#1735): a11y rules (FR-019), no user-visible literal (FR-014, SC-004),
// logical start/end layout only (FR-016, R14), and no colour literal outside the theme (2174 SC-014).
const js = require("@eslint/js");
const tseslint = require("typescript-eslint");
const i18next = require("eslint-plugin-i18next");
const a11y = require("eslint-plugin-react-native-a11y");
const hooks = require("eslint-plugin-react-hooks");
const globals = require("globals");
const designTokens = require("./eslint-rules/design-tokens");

const PHYSICAL =
  "^(left|right|marginLeft|marginRight|paddingLeft|paddingRight|borderLeft.*|borderRight.*)$";
const physicalLayout = [
  {
    selector: `Property[key.name=/${PHYSICAL}/]`,
    message: "Use logical start/end layout (start, end, marginStart, paddingEnd, ...), never left/right (FR-016).",
  },
  {
    selector: `Property[key.value=/${PHYSICAL}/]`,
    message: "Use logical start/end layout (start, end, marginStart, paddingEnd, ...), never left/right (FR-016).",
  },
  {
    selector: "Property[key.name='textAlign'][value.value=/^(left|right)$/]",
    message: "Use textAlign 'start'/'end' (FR-016).",
  },
];

// A colour is a theme token (2174 SC-014): a hex, rgb()/hsl() or named colour literal in a style or a
// colour prop is an error outside src/theme/. "transparent" is no colour and stays allowed.
const HEX_OR_FUNCTION = "^#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$|^(rgb|rgba|hsl|hsla)\\(";
const NAMED =
  "^(white|black|red|green|blue|yellow|orange|purple|pink|brown|gray|grey|cyan|magenta|lime|navy|teal|olive|maroon|silver|gold|indigo|violet)$";
const COLOUR_KEY = "[cC]olou?r$";
const colourMessage = "Use a theme colour (theme.colors.*, extraColors.*), never a colour literal outside src/theme/ (2174 SC-014).";
const colourLiterals = [
  { selector: `Property[value.value=/${HEX_OR_FUNCTION}/]`, message: colourMessage },
  { selector: `Property[key.name=/${COLOUR_KEY}/][value.value=/${NAMED}/i]`, message: colourMessage },
  { selector: `JSXAttribute[value.value=/${HEX_OR_FUNCTION}/]`, message: colourMessage },
  { selector: `JSXAttribute[name.name=/${COLOUR_KEY}/][value.value=/${NAMED}/i]`, message: colourMessage },
];

// The kit (src/ui) wraps these Paper components; a screen uses AppButton, AppTextField, AppDialog,
// AppText, AppCard, OverflowMenu or SelectField instead (#2381 M4, M5.9). Other Paper imports (Icon, ...) stay allowed.
const paperBan = {
  paths: [
    {
      name: "react-native-paper",
      importNames: ["Button", "TextInput", "Dialog", "Menu", "Searchbar", "Text", "Surface", "Card"],
      message: "Use the kit in src/ui (AppButton, AppTextField, AppDialog, AppText, AppCard, OverflowMenu, SelectField), not Paper directly (docs/development/ui-design-rules.md).",
    },
  ],
};

module.exports = tseslint.config(
  { ignores: ["dist/**", "dist-mock/**", "dist-e2e/**", "coverage/**", ".expo/**", "node_modules/**", "src/theme/tokens.generated.ts", "*.config.js", "eslint-rules/**"] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ["src/**/*.{ts,tsx}", "app/**/*.{ts,tsx}"],
    plugins: { i18next, "react-native-a11y": a11y, "react-hooks": hooks, "design-tokens": designTokens },
    rules: {
      // #2381 M4: radii, spacing and type are tokens. Existing violations are baselined in
      // eslint-suppressions.json; M5 prunes it per area (docs/development/ui-design-rules.md).
      "design-tokens/no-raw-radius": "error",
      "design-tokens/no-raw-spacing": "error",
      "design-tokens/no-raw-type": "error",
      "no-restricted-imports": ["error", paperBan],
      ...a11y.configs.all.rules,
      // A hint is optional; the rule would demand one beside every label (FR-019 asks for names).
      "react-native-a11y/has-accessibility-hint": "off",
      "react-hooks/rules-of-hooks": "error",
      "i18next/no-literal-string": ["error", { mode: "jsx-text-only" }],
      "no-restricted-syntax": ["error", ...physicalLayout, ...colourLiterals],
    },
  },
  {
    // The kit is where Paper's components are wrapped and where type roles are mapped.
    files: ["src/ui/**/*.{ts,tsx}"],
    rules: { "no-restricted-imports": "off", "design-tokens/no-raw-type": "off" },
  },
  {
    // The theme is where colour literals live: physical layout is still restricted there.
    files: ["src/theme/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-syntax": ["error", ...physicalLayout],
      "no-restricted-imports": "off",
      "design-tokens/no-raw-type": "off",
      "design-tokens/no-raw-radius": "off",
      "design-tokens/no-raw-spacing": "off",
    },
  },
  {
    // Font loading names the families.
    files: ["src/platform/fonts.ts"],
    rules: { "design-tokens/no-raw-type": "off" },
  },
  {
    // Jest mocks are hoisted CommonJS; the support files are plain Node scripts.
    files: ["tests/**/*.{ts,tsx,js}"],
    languageOptions: { globals: { ...globals.node, ...globals.jest } },
    rules: { "@typescript-eslint/no-require-imports": "off" },
  },
  {
    // Playwright specs run in Node; their page callbacks run in the browser.
    files: ["e2e/**/*.{ts,mjs}"],
    languageOptions: { globals: { ...globals.node, ...globals.browser } },
  },
);
