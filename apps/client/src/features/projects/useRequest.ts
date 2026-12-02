// A dialog's one request at a time (#2061 M4b): busy while it runs, a translated failure when it is
// refused, and nothing after the dialog is gone.
import { useCallback, useEffect, useRef, useState } from "react";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";

export function useRequest() {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const run = useCallback(
    <T>(request: () => Promise<T>, onDone: (value: T) => void) => {
      setBusy(true);
      setFailure(null);
      request().then(
        (value) => {
          if (!mounted.current) return;
          setBusy(false);
          onDone(value);
        },
        (err: unknown) => {
          if (!mounted.current) return;
          setBusy(false);
          setFailure(errorKeyOf(err));
        },
      );
    },
    [],
  );
  const clear = useCallback(() => setFailure(null), []);
  return { busy, failure, run, clear };
}
