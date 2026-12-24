// Pictures attached to a prompt (#2061 T060): the daemon's limits (crates/micold-core
// structured/attachment.rs), checked here first so a refusal is shown before anything is sent. The
// format is read from the bytes, never the name, as the daemon reads it.
import { encodeBase64, type PromptImage } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";

/** The largest picture the agent accepts. */
export const MAX_IMAGE_BYTES = 3_750_000;
/** The most pictures one prompt carries. */
export const MAX_IMAGES_PER_MESSAGE = 20;
/** The most picture bytes one prompt carries in all. */
export const MAX_MESSAGE_IMAGE_BYTES = 9 * 1024 * 1024;

export interface Picture {
  name: string;
  size: number;
  /** Standard base64. */
  data: string;
}

const starts = (b: Uint8Array, sig: readonly number[], at = 0) => sig.every((v, i) => b[at + i] === v);
const ascii = (s: string) => [...s].map((c) => c.charCodeAt(0));

/** Whether `bytes` are a PNG, JPEG, GIF or WebP picture. */
export function isPicture(bytes: Uint8Array): boolean {
  return (
    starts(bytes, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) ||
    starts(bytes, [0xff, 0xd8, 0xff]) ||
    starts(bytes, ascii("GIF87a")) ||
    starts(bytes, ascii("GIF89a")) ||
    (bytes.length >= 12 && starts(bytes, ascii("RIFF")) && starts(bytes, ascii("WEBP"), 8))
  );
}

export type Admission = { ok: true; picture: Picture } | { ok: false; refusal: MessageId; name: string };

/** Attach the file `name` holding `bytes` to a prompt that already holds `held`, or say why not. */
export function admitPicture(held: readonly Picture[], name: string, bytes: Uint8Array): Admission {
  const no = (refusal: MessageId): Admission => ({ ok: false, refusal, name });
  if (!isPicture(bytes)) return no("attach.notPicture");
  if (bytes.length > MAX_IMAGE_BYTES) return no("attach.tooLarge");
  if (held.length >= MAX_IMAGES_PER_MESSAGE) return no("attach.tooMany");
  if (held.reduce((sum, p) => sum + p.size, 0) + bytes.length > MAX_MESSAGE_IMAGE_BYTES) return no("attach.messageTooLarge");
  return { ok: true, picture: { name, size: bytes.length, data: encodeBase64(bytes) } };
}

/** The pictures as the prompt sends them. */
export const promptImages = (pictures: readonly Picture[]): PromptImage[] => pictures.map(({ name, data }) => ({ name, data }));
