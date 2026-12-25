// Guarded browser storage (2174 R7): the locale and the browser preferences keep small values in
// `localStorage`. Storage may be absent or throw (private mode, blocked cookies, a full quota); a
// read then finds nothing and a write goes nowhere, so a choice lasts for the page only.

export interface KeyValueStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** The value under `key`, or undefined when there is none or the storage cannot be read. */
export function safeRead(storage: KeyValueStorage | undefined, key: string): string | undefined {
  try {
    return storage?.getItem(key) ?? undefined;
  } catch {
    return undefined;
  }
}

/** Writes `value` under `key`; a storage that throws keeps nothing, without an error. */
export function safeWrite(storage: KeyValueStorage | undefined, key: string, value: string): void {
  try {
    storage?.setItem(key, value);
  } catch {
    // the value lasts for this page only
  }
}

/** This browser's `localStorage`, or undefined where there is none or reaching it throws. */
export function browserStorage(): KeyValueStorage | undefined {
  try {
    return typeof window !== "undefined" ? window.localStorage : undefined;
  } catch {
    return undefined;
  }
}

/** This window's `sessionStorage`, kept over a reload; undefined where there is none or reaching it throws. */
export function windowStorage(): KeyValueStorage | undefined {
  try {
    return typeof window !== "undefined" ? window.sessionStorage : undefined;
  } catch {
    return undefined;
  }
}
