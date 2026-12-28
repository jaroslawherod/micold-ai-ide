// One value saved as it is changed (#3072): while it is saved, the control shows what was asked for and takes
// nothing; a refusal brings the stored value back with its reason. Kept under `key`, as a card's request is.
import type { MessageId } from "../../i18n/catalog";
import { useDraft } from "../../platform/drafts";
import { useKeptRequest } from "../../platform/api/useKeptRequest";

export interface SavedValue<T> {
  shown: T;
  busy: boolean;
  failure: MessageId | null;
  change(value: T): void;
}

export function useSavedValue<T extends string | boolean>(key: string, stored: T, save: (value: T) => Promise<unknown>): SavedValue<T> {
  const { busy, failure, run } = useKeptRequest(key);
  const [asked, setAsked] = useDraft<T | null>(`asked:${key}`, null);
  return {
    shown: busy && asked !== null ? asked : stored,
    busy,
    failure,
    change: (value) => {
      if (busy || value === stored) return;
      setAsked(value);
      run(() => save(value), () => {});
    },
  };
}
