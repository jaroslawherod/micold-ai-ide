// Files the user picks or drops in the browser (#2061 T060), read to bytes. Elsewhere there is no
// picker: `pickFiles` resolves empty and `onFileDrop` attaches nothing.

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

/** Calls `onFiles` with the files dropped on `node` (a DOM element on the web); returns the detach. */
export function onFileDrop(node: unknown, onFiles: (files: PickedFile[]) => void): () => void {
  if (typeof HTMLElement === "undefined" || !(node instanceof HTMLElement)) return () => undefined;
  const over = (e: DragEvent) => {
    if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
  };
  const drop = (e: DragEvent) => {
    const files = e.dataTransfer?.files;
    if (!files?.length) return;
    e.preventDefault();
    void read(files).then(onFiles, () => undefined);
  };
  node.addEventListener("dragover", over);
  node.addEventListener("drop", drop);
  return () => {
    node.removeEventListener("dragover", over);
    node.removeEventListener("drop", drop);
  };
}
