// Every scroll area's scrollbar takes the theme's colours (#3525). Both properties are inherited, so the
// root says them once for the pages, menus and dialogs under it. `color-scheme` is what a browser without
// `scrollbar-color` follows. The width is left alone: a thin bar is hard to drag.
import { useEffect } from "react";

export function useThemedScrollbars(thumb: string, scheme: "light" | "dark"): void {
  useEffect(() => {
    // Absent outside a browser, as in the static export.
    const root = globalThis.document?.documentElement?.style;
    root?.setProperty("scrollbar-color", `${thumb} transparent`);
    root?.setProperty("color-scheme", scheme);
  }, [thumb, scheme]);
}
