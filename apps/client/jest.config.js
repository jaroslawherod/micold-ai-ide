// Jest for the web client (#1735), three projects:
//  - `web` (`jest-expo/web`): react-native-web in jsdom, for logic that touches `window`,
//    `matchMedia` and `navigator` (platform wrappers, i18n, theme).
//  - `components` (`jest-expo`): native host components, which Testing Library queries; the
//    react-native-web DOM host is not supported by its renderer.
// Coverage goes to lcov for scripts/ci/diff-coverage.py. babel-plugin-istanbul instruments only files under
// the process cwd, so `pnpm test` runs Jest from the repository root (package.json).
const path = require("path");
const { maxWorkers } = require("./tests/support/jestWorkers");
const transformIgnorePatterns = [
  "node_modules/(?!\\.pnpm/|((jest-)?react-native|@react-native(-community)?|expo(nent)?|@expo(nent)?/.*|@expo-google-fonts/.*|react-navigation|standard-navigation|@react-navigation/.*|@sentry/react-native|native-base|react-native-svg|react-native-paper|react-native-safe-area-context|@formatjs/.*|intl-messageformat|zustand|marked|lowlight|devlop))",
];
const shared = {
  rootDir: __dirname,
  moduleNameMapper: { "\\.(ttf|css)$": "<rootDir>/tests/support/fileStub.js" },
  transformIgnorePatterns,
};

const workers = maxWorkers();

module.exports = {
  ...(workers === undefined ? {} : { maxWorkers: workers }),
  collectCoverageFrom: [
    "src/**/*.{ts,tsx}",
    "app/**/*.{ts,tsx}",
    "../../packages/protocol/src/**/*.ts",
    "!src/theme/tokens.generated.ts",
    "!**/*.d.ts",
  ],
  coverageDirectory: "<rootDir>/coverage",
  coverageReporters: ["lcov", "text-summary"],
  projects: [
    {
      // The protocol package's tests (#1735 M2) run here, so one lcov covers both packages. Its own
      // rootDir makes `src/**` above match the package's sources for instrumentation.
      displayName: "protocol",
      rootDir: path.join(__dirname, "../../packages/protocol"),
      testEnvironment: "node",
      testMatch: ["<rootDir>/tests/**/*.test.ts"],
      transform: { "\\.ts$": [require.resolve("babel-jest"), { presets: [require.resolve("babel-preset-expo")] }] },
    },
    {
      ...shared,
      displayName: "web",
      preset: "jest-expo/web",
      testMatch: ["<rootDir>/tests/**/*.test.ts"],
    },
    {
      ...shared,
      displayName: "components",
      preset: "jest-expo",
      setupFiles: ["<rootDir>/tests/support/nativeSetup.js"],
      setupFilesAfterEnv: ["<rootDir>/tests/support/preloadNative.js", "<rootDir>/tests/support/resetSidebarState.js"],
      testMatch: ["<rootDir>/tests/**/*.test.tsx"],
    },
  ],
};
