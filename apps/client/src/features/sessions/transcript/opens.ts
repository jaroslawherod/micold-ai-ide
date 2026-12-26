// How many transcripts were opened (#3001): each open's number, also across mounts of the view, so that a
// change whose answer was lost can wait for the open that came after it.
let opens = 0;

/** Counts an open that was answered; its number. */
export const nextOpen = (): number => ++opens;
/** The number of the newest open that was answered. */
export const lastOpen = (): number => opens;
