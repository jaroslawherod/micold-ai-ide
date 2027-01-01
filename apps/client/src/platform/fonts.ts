// Inter (text, theme A of #2381), Fira Mono (code) and Paper's MaterialCommunityIcons (icons, 2174 R2) ship inside the export (FR-003, US4 scenario 3): the files come
// from the `@expo-google-fonts` packages through the bundler, never from a CDN. Loading goes through
// `loadFonts` so a browser without the font-loading API keeps the system fonts (Principle VI).
import * as Font from "expo-font";

/* eslint-disable @typescript-eslint/no-require-imports */
export const fontAssets = {
  Inter_400Regular: require("@expo-google-fonts/inter/400Regular/Inter_400Regular.ttf"),
  Inter_500Medium: require("@expo-google-fonts/inter/500Medium/Inter_500Medium.ttf"),
  Inter_600SemiBold: require("@expo-google-fonts/inter/600SemiBold/Inter_600SemiBold.ttf"),
  FiraMono_400Regular: require("@expo-google-fonts/fira-mono/400Regular/FiraMono_400Regular.ttf"),
  FiraMono_500Medium: require("@expo-google-fonts/fira-mono/500Medium/FiraMono_500Medium.ttf"),
  FiraMono_700Bold: require("@expo-google-fonts/fira-mono/700Bold/FiraMono_700Bold.ttf"),
  // Keyed by the family `@expo/vector-icons/MaterialCommunityIcons` renders with, so Paper's icons
  // find it loaded.
  "material-community": require("@expo/vector-icons/build/vendor/react-native-vector-icons/Fonts/MaterialCommunityIcons.ttf"),
} as const;
/* eslint-enable @typescript-eslint/no-require-imports */

export const sansFamily = "Inter_400Regular";
export const sansMediumFamily = "Inter_500Medium";
export const sansSemiBoldFamily = "Inter_600SemiBold";
/** Text falls back to the system UI font while the bundle loads or when it fails (FR-005). */
export const sansFallbackStack = 'system-ui, -apple-system, "Segoe UI", sans-serif';
export const monoFamily = "FiraMono_400Regular";
/** The terminal's family, as xterm takes it: a CSS font stack led by the bundled face. */
export const terminalFontStack = `${monoFamily}, monospace`;
/** What the terminal measures with until the bundled face has loaded. */
export const terminalLoadingFamily = "monospace";
/** The icon font of Paper's `icon` props (`@expo/vector-icons` MaterialCommunityIcons). */
export const iconFamily = "material-community";

export const fontFamilies: readonly string[] = Object.keys(fontAssets);

/** The family for a numeric token weight: 400 regular, 500 medium, 600 and above semibold. */
export function sansFamilyForWeight(weight: number): string {
  if (weight >= 600) return sansSemiBoldFamily;
  if (weight >= 500) return sansMediumFamily;
  return sansFamily;
}

export type FontLoader = (assets: typeof fontAssets) => Promise<unknown>;

/** Load the bundled fonts through `loader`; false (system fonts stay) when there is none or it fails. */
export async function loadFonts(loader: FontLoader | undefined): Promise<boolean> {
  if (!loader) return false;
  try {
    await loader(fontAssets);
    return true;
  } catch {
    return false;
  }
}

/** The loader of this browser, or undefined where the font-loading API is absent. */
function browserLoader(): FontLoader | undefined {
  const hasFontApi =
    typeof document !== "undefined" && typeof (document as { fonts?: unknown }).fonts !== "undefined";
  return hasFontApi ? (assets) => Font.loadAsync(assets) : undefined;
}

export function loadBundledFonts(): Promise<boolean> {
  return loadFonts(browserLoader());
}

/**
 * Resolves once the terminal's face can be measured. xterm sizes its cells from the font at hand, so
 * it takes the bundled stack only after this. `document.fonts.load` still waits for the file where
 * the loader gave up on a slow one. A failure resolves too: the stack then draws in `monospace`.
 */
export async function loadTerminalFont(): Promise<void> {
  await loadBundledFonts();
  if (typeof document === "undefined") return;
  await (document as { fonts?: { load(font: string): Promise<unknown> } }).fonts?.load(`1em ${monoFamily}`).catch(() => undefined);
}
