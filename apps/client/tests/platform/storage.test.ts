// The guarded key-value storage shared by the locale store and the browser preferences (2174 T047).
import { safeRead, safeWrite, type KeyValueStorage } from "../../src/platform/storage";

const throwing: KeyValueStorage = {
  getItem: () => {
    throw new Error("SecurityError");
  },
  setItem: () => {
    throw new Error("QuotaExceededError");
  },
};

describe("guarded storage", () => {
  it("reads and writes through a working storage", () => {
    const data: Record<string, string> = {};
    const storage: KeyValueStorage = { getItem: (k) => data[k] ?? null, setItem: (k, v) => void (data[k] = v) };
    safeWrite(storage, "micold.x", "1");
    expect(data["micold.x"]).toBe("1");
    expect(safeRead(storage, "micold.x")).toBe("1");
    expect(safeRead(storage, "micold.missing")).toBeUndefined();
  });

  it("reads nothing and writes nowhere, without an error, when the storage is absent or throws", () => {
    expect(safeRead(undefined, "k")).toBeUndefined();
    expect(() => safeWrite(undefined, "k", "v")).not.toThrow();
    expect(safeRead(throwing, "k")).toBeUndefined();
    expect(() => safeWrite(throwing, "k", "v")).not.toThrow();
  });

  it("is the storage the locale store reads its choice from", () => {
    const { createLocaleStore, LOCALE_STORAGE_KEY } = require("../../src/i18n/localeStore");
    expect(createLocaleStore({ storage: throwing, languages: () => ["pl"] }).getState().locale).toBe("pl");
    const data: Record<string, string> = { [LOCALE_STORAGE_KEY]: "en" };
    const storage: KeyValueStorage = { getItem: (k) => data[k] ?? null, setItem: (k, v) => void (data[k] = v) };
    expect(createLocaleStore({ storage, languages: () => ["pl"] }).getState().locale).toBe("en");
  });
});
