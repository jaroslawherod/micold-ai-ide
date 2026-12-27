// #2989 FR-002 (data-model.md *Selection*): which coordinator the desk shows, and what the browser and
// the window remember of it.
import type { CoordinatorView } from "@micold/protocol";
import { deskHref, windowDesk } from "../../../../src/features/coordination/desk/address";
import { LAST_KEY, WINDOW_KEY, lastShown, rememberShown, resolveSelection, windowChoice } from "../../../../src/features/coordination/desk/selection";

const list = ["a", "b", "c"].map((id) => ({ id, name: id }) as CoordinatorView);

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
});
afterEach(() => jest.restoreAllMocks());

describe("resolveSelection", () => {
  it.each([
    ["the one the address names", list, "b", "c", "b"],
    ["the first for an address that names none that exists", list, "gone", "c", "a"],
    ["the remembered one without an address", list, undefined, "c", "c"],
    ["the first when the remembered one was removed", list, undefined, "gone", "a"],
    ["the first when nothing is remembered", list, undefined, undefined, "a"],
    ["none in an empty list", [], "a", "b", undefined],
  ])("picks %s", (_, coordinators, id, remembered, expected) => {
    expect(resolveSelection(coordinators, id, remembered)).toBe(expected);
  });
});

describe("the remembered ids", () => {
  it("writes both keys when a coordinator is shown", () => {
    rememberShown("b");
    expect(window.localStorage.getItem(LAST_KEY)).toBe("b");
    expect(window.sessionStorage.getItem(WINDOW_KEY)).toBe("b");
  });

  it("lets the window's choice win over the browser's for the way back, not for a fresh visit", () => {
    rememberShown("b");
    window.localStorage.setItem(LAST_KEY, "c"); // another window picked c since
    expect(windowChoice()).toBe("b");
    expect(lastShown()).toBe("c");
  });

  it("falls back to the browser's choice in a new window", () => {
    window.localStorage.setItem(LAST_KEY, "c");
    expect(windowChoice()).toBe("c");
  });

  it("reads storage that throws as nothing, and does not throw on a write", () => {
    jest.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    jest.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(() => rememberShown("b")).not.toThrow();
    expect(windowChoice()).toBeUndefined();
    expect(lastShown()).toBeUndefined();
  });

  it("reads absent storage as nothing", () => {
    jest.spyOn(window, "localStorage", "get").mockImplementation(() => {
      throw new Error("denied");
    });
    jest.spyOn(window, "sessionStorage", "get").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(windowChoice()).toBeUndefined();
  });
});

describe("windowDesk", () => {
  it("is this window's coordinator", () => {
    rememberShown("b");
    window.localStorage.setItem(LAST_KEY, "c");
    expect(windowDesk()).toEqual(deskHref("b"));
    expect(deskHref("b")).toEqual({ pathname: "/coordinator", params: { id: "b" } });
  });

  it("is the main address when nothing is remembered", () => {
    expect(windowDesk()).toEqual({ pathname: "/", params: {} });
  });
});
