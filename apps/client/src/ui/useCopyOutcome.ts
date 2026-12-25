// Copy with an outcome to show (#1729 FR-021, #2377 FR-012): `copy()` hands `value` to the platform
// clipboard helper, and `outcome` says whether the browser let it. The outcome clears when `value`
// changes (the shown text is no longer what was copied) and on each new press, so a repeated
// result is announced again. A copy still pending then is dropped: its result is for the old text
// or an older press (a code block's text changes while its message streams).
import { useEffect, useRef, useState } from "react";
import { copyText } from "../platform/clipboard";

export type CopyOutcome = "idle" | "copied" | "failed";

export function useCopyOutcome(value: string): { outcome: CopyOutcome; copy(): void } {
  const [outcome, setOutcome] = useState<CopyOutcome>("idle");
  // Bumped on each press and each change of `value`; a copy reports only while it is current.
  const current = useRef(0);
  useEffect(() => {
    current.current += 1;
    setOutcome("idle");
  }, [value]);
  const copy = () => {
    const press = ++current.current;
    setOutcome("idle");
    copyText(value).then((ok) => {
      if (press === current.current) setOutcome(ok ? "copied" : "failed");
    });
  };
  return { outcome, copy };
}
