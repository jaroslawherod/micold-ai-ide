// Files the user picks, drops or pastes in the browser (#2061 T060, #3526), read to bytes. Elsewhere there is no
// picker: `pickFiles` resolves empty and `onFileDrop` and `onFilePaste` attach nothing.

export interface PickedFile {
  name: string;
  bytes: Uint8Array;
  /** The browser could not read it: `bytes` is empty, and it is refused by name (#3520). */
  unreadable?: boolean;
}

const read = async (files: ArrayLike<File>): Promise<PickedFile[]> =>
  Promise.all(
    Array.from(files).map((f) =>
      f.arrayBuffer().then(
        (data): PickedFile => ({ name: f.name, bytes: new Uint8Array(data) }),
        (): PickedFile => ({ name: f.name, bytes: new Uint8Array(), unreadable: true }),
      ),
    ),
  );

/** Opens the browser's file picker for pictures; resolves with what the user chose. */
export function pickFiles(): Promise<PickedFile[]> {
  if (typeof document === "undefined") return Promise.resolve([]);
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.accept = "image/png,image/jpeg,image/gif,image/webp";
    input.onchange = () => void read(input.files ?? []).then(resolve, () => resolve([]));
    input.click();
  });
}

const isElement = (node: unknown): node is HTMLElement => typeof HTMLElement !== "undefined" && node instanceof HTMLElement;

/** Calls `onFiles` with the files dropped on `node` (a DOM element on the web), and `onDragging` while files are
 * dragged over it; returns the detach. */
export function onFileDrop(node: unknown, onFiles: (files: PickedFile[]) => void, onDragging: (over: boolean) => void = () => undefined): () => void {
  if (!isElement(node)) return () => undefined;
  const hasFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");
  const over = (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    onDragging(true);
  };
  const leave = (e: DragEvent) => {
    // Moving from one child to another is no leaving.
    if (!node.contains(e.relatedTarget as Node | null)) onDragging(false);
  };
  const drop = (e: DragEvent) => {
    onDragging(false);
    const files = e.dataTransfer?.files;
    if (!files?.length) return;
    e.preventDefault();
    void read(files).then(onFiles, () => undefined);
  };
  node.addEventListener("dragenter", over);
  node.addEventListener("dragover", over);
  node.addEventListener("dragleave", leave);
  node.addEventListener("drop", drop);
  return () => {
    node.removeEventListener("dragenter", over);
    node.removeEventListener("dragover", over);
    node.removeEventListener("dragleave", leave);
    node.removeEventListener("drop", drop);
    onDragging(false);
  };
}

/** Calls `onFiles` with the files and images pasted on `node`; returns the detach. A clipboard that holds text too
 * (a copy from a document) pastes as text, as does a paste into a text field of `node` outside `field`. */
export function onFilePaste(node: unknown, field: unknown, onFiles: (files: PickedFile[]) => void): () => void {
  if (!isElement(node)) return () => undefined;
  const paste = (e: ClipboardEvent) => {
    const files = Array.from(e.clipboardData?.files ?? []);
    if (files.length === 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.matches?.("input, textarea") && !(isElement(field) && field.contains(target))) return;
    // A file manager's copy names its files as text.
    const text = e.clipboardData?.getData("text/plain").trim() ?? "";
    if (text && !text.split(/\r?\n/).every((line) => files.some((f) => line.endsWith(f.name)))) return;
    e.preventDefault();
    void read(files).then(onFiles, () => undefined);
  };
  node.addEventListener("paste", paste);
  return () => node.removeEventListener("paste", paste);
}
