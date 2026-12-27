// The message being written to a session (#2989), shared by the composer and the queue's take-back
// (#3001): its text and pictures under the session's own keys, so they outlive a remount of the page.
import type { PromptImage, SessionId } from "@micold/protocol";
import { useDraft } from "../../../platform/drafts";
import type { Picture } from "./attachments";
import { appended, type QueueTake } from "./queue";

export const NO_PICTURES: Picture[] = [];

export function useComposerDraft(sessionId: SessionId) {
  const [text, setText] = useDraft(`prompt:${sessionId}`, "");
  const [pictures, setPictures] = useDraft(`prompt-pictures:${sessionId}`, NO_PICTURES);
  return { text, setText, pictures, setPictures };
}

/** The waiting message being taken back into the draft, if any: while there is one the draft is not sent. */
export const useQueueTake = (sessionId: SessionId) => useDraft<QueueTake | null>(`queue-take:${sessionId}`, null);

/** The bytes a standard base64 text holds. */
const bytesOf = (data: string): number => Math.floor((data.length * 3) / 4) - (data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0);

/** Puts a message after what the draft holds. The limits are checked by Send, as for any draft. */
export function putBack({ setText, setPictures }: Pick<ReturnType<typeof useComposerDraft>, "setText" | "setPictures">, message: { text: string; images: readonly PromptImage[] }): void {
  setText((now) => appended(now, message.text));
  if (message.images.length > 0) setPictures((now) => [...now, ...message.images.map(({ name, data }) => ({ name, data, size: bytesOf(data) }))]);
}
