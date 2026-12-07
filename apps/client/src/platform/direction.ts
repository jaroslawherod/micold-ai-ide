import { useSyncExternalStore } from "react";

// The page's text direction, guarded like `colorScheme.ts`: react-native-web fixes `I18nManager.isRTL`
// to false, so the JS side of a mirrored layout (arrow keys, drag sign, slide-in edge, chevrons) reads
// the document instead (2232 FR-008). CSS logical properties already mirror from `dir`.
const RTL_LANGUAGES = new Set(["ar", "he", "fa", "ur", "ps", "sd", "ug", "yi", "dv"]);

/** Whether the page lays out right to left: `dir="rtl"` on the root, or, with no `dir`, an RTL `lang`. */
export function isRtl(): boolean {
  try {
    if (typeof document === "undefined") return false;
    const root = document.documentElement;
    const dir = root.getAttribute("dir")?.toLowerCase();
    if (dir === "rtl") return true;
    if (dir === "ltr") return false;
    const language = root.getAttribute("lang")?.toLowerCase().split("-")[0];
    return !!language && RTL_LANGUAGES.has(language);
  } catch {
    return false;
  }
}

function subscribe(onChange: () => void): () => void {
  if (typeof document === "undefined" || typeof MutationObserver === "undefined") return () => {};
  const observer = new MutationObserver(onChange);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["dir", "lang"] });
  return () => observer.disconnect();
}

/** `isRtl()` as React state: re-renders when the root's `dir` or `lang` changes, so a direction set
 * after the first render (or switched later) reaches every mirrored component. */
export function useIsRtl(): boolean {
  return useSyncExternalStore(subscribe, isRtl, () => false);
}
