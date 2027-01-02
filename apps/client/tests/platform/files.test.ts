import { onFileDrop, onFilePaste, pickFiles } from "../../src/platform/files";

const file = (name: string, bytes: number[]) => ({ name, arrayBuffer: async () => new Uint8Array(bytes).buffer });

// The input `pickFiles` creates, captured when it is clicked.
function stubPicker(): HTMLInputElement {
  const input = document.createElement("input");
  jest.spyOn(document, "createElement").mockReturnValueOnce(input);
  jest.spyOn(input, "click").mockImplementation(() => undefined);
  return input;
}

describe("files", () => {
  afterEach(() => jest.restoreAllMocks());

  it("pickFiles resolves with the bytes of the chosen files", async () => {
    const input = stubPicker();
    const picked = pickFiles();
    Object.defineProperty(input, "files", { value: [file("a.png", [1, 2])] });
    input.onchange?.(new Event("change"));
    const [a] = (await picked) as [{ name: string; bytes: Uint8Array }];
    expect(input.accept).toContain("image/png");
    expect(a.name).toBe("a.png");
    expect(Array.from(a.bytes)).toEqual([1, 2]);
  });

  it("pickFiles marks a file it cannot read, so that it is refused by name (#3520)", async () => {
    const input = stubPicker();
    const picked = pickFiles();
    Object.defineProperty(input, "files", {
      value: [{ name: "x", arrayBuffer: () => Promise.reject(new Error("no")) }],
    });
    input.onchange?.(new Event("change"));
    expect(await picked).toEqual([{ name: "x", bytes: new Uint8Array(), unreadable: true }]);
  });

  it("onFileDrop reads dropped files and detaches", async () => {
    const node = document.createElement("div");
    const got = jest.fn();
    const detach = onFileDrop(node, got);
    const event = (type: string, dataTransfer: unknown) => {
      const e = new Event(type, { cancelable: true });
      Object.defineProperty(e, "dataTransfer", { value: dataTransfer });
      node.dispatchEvent(e);
      return e;
    };
    expect(event("dragover", { types: ["Files"] }).defaultPrevented).toBe(true);
    expect(event("dragover", { types: ["text/plain"] }).defaultPrevented).toBe(false);
    expect(event("drop", { files: [] }).defaultPrevented).toBe(false);
    expect(event("drop", { files: [file("b.png", [3])] }).defaultPrevented).toBe(true);
    await new Promise((r) => setTimeout(r, 0));
    expect(got).toHaveBeenCalledWith([{ name: "b.png", bytes: new Uint8Array([3]) }]);
    detach();
    event("drop", { files: [file("c.png", [4])] });
    await new Promise((r) => setTimeout(r, 0));
    expect(got).toHaveBeenCalledTimes(1);
  });

  it("onFileDrop attaches nothing to a non-DOM node", () => {
    expect(() => onFileDrop({}, jest.fn())()).not.toThrow();
  });

  it("onFileDrop says when files are over the node, not when they move between its children (#3526)", () => {
    const node = document.createElement("div");
    const child = node.appendChild(document.createElement("p"));
    const seen = jest.fn();
    const detach = onFileDrop(node, jest.fn(), seen);
    const drag = (type: string, more: object = {}) => {
      const e = new Event(type, { bubbles: true, cancelable: true });
      Object.assign(e, { dataTransfer: { types: ["Files"] }, ...more });
      node.dispatchEvent(e);
      return e;
    };
    expect(drag("dragover").defaultPrevented).toBe(true);
    drag("dragleave", { relatedTarget: child });
    expect(seen.mock.calls).toEqual([[true]]);
    drag("dragleave", { relatedTarget: null });
    expect(seen).toHaveBeenLastCalledWith(false);
    detach();
  });

  describe("onFilePaste (#3526)", () => {
    const paste = (target: Element, files: unknown[], text = "") => {
      const e = new Event("paste", { bubbles: true, cancelable: true });
      Object.defineProperty(e, "clipboardData", { value: { files, getData: () => text } });
      target.dispatchEvent(e);
      return e;
    };
    const chat = () => {
      const node = document.createElement("div");
      const box = node.appendChild(document.createElement("div"));
      const prompt = box.appendChild(document.createElement("textarea"));
      const other = node.appendChild(document.createElement("textarea"));
      const got = jest.fn();
      const detach = onFilePaste(node, box, got);
      return { node, prompt, other, got, detach };
    };

    it("attaches pasted files, also one a file manager names as text", async () => {
      const { prompt, node, got, detach } = chat();
      expect(paste(prompt, [file("a.png", [1])]).defaultPrevented).toBe(true);
      expect(paste(node, [file("b.png", [2])], "/home/u/b.png").defaultPrevented).toBe(true);
      await new Promise((r) => setTimeout(r));
      expect(got.mock.calls.map(([files]) => files[0].name)).toEqual(["a.png", "b.png"]);
      detach();
      expect(paste(prompt, [file("c.png", [3])]).defaultPrevented).toBe(false);
    });

    it("leaves text alone: plain text, text with a picture of it, and another field's paste", () => {
      const { prompt, other, got } = chat();
      expect(paste(prompt, [], "hello").defaultPrevented).toBe(false);
      expect(paste(prompt, [file("image.png", [1])], "cells of a table").defaultPrevented).toBe(false);
      expect(paste(other, [file("a.png", [1])]).defaultPrevented).toBe(false);
      expect(got).not.toHaveBeenCalled();
    });
  });
});
