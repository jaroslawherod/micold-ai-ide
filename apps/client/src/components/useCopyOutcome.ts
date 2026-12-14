// Copy with an outcome to show (#1729 FR-021, #2377 FR-012): `copy()` hands `value` to the platform
// clipboard helper, and `outcome` says whether the browser let it. The outcome clears when `value`
// changes (the shown text is no longer what was copied) and on each new press, so a repeated
// result is announced again.
import { useEffect, useState } from "react";
import { copyText } from "../platform/clipboard";

export type CopyOutcome = "idle" | "copied" | "failed";

export function useCopyOutcome(value: string): { outcome: CopyOutcome; copy(): void } {
  const [outcome, setOutcome] = useState<CopyOutcome>("idle");
  useEffect(() => setOutcome("idle"), [value]);
  const copy = () => {
    setOutcome("idle");
    copyText(value).then((ok) => setOutcome(ok ? "copied" : "failed"));
  };
  return { outcome, copy };
}
