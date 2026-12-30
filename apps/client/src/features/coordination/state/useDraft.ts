// The unsaved text of one thing the user edits (#3160), with the version it was started from. Kept outside the
// component: going back, to another view or to another layout does not lose it.
import { useState } from "react";

export interface Draft {
  text: string;
  /** The version the text was made from; none for something that did not exist. */
  base: string | undefined;
}

const drafts = new Map<string, Draft>();

export function useDraft(key: string): [Draft | undefined, (draft: Draft | undefined) => void] {
  const [, set] = useState(0);
  return [
    drafts.get(key),
    (draft) => {
      if (draft) drafts.set(key, draft);
      else drafts.delete(key);
      set((n) => n + 1);
    },
  ];
}
