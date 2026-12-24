// Where the focus goes when a dialog closes: back to the control that opened it (#2915, FR-029), or the
// next Tab starts at the top of the page.
import { useEffect } from "react";

/** Remembers what had the focus when the component mounted, and gives it back when it unmounts. */
export function useReturnFocus(): void {
  useEffect(() => {
    if (typeof document === "undefined") return;
    const opener = document.activeElement;
    return () => {
      if (opener instanceof HTMLElement && opener !== document.body && opener.isConnected) opener.focus();
    };
  }, []);
}
