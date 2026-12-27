// 2376: Up and Down in the composer step through the messages sent to the session (US1 to US3), through
// real key presses, as caret movement is what differs between engines (SC-003).
import { expect, test, type Locator, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const SESSION = "d1-p1-l1-s1";
type Mock = { addPrompts(session: string, texts: string[]): void; clearTranscript(session: string): void; refuseNextPrompt(): void };

/** Prompts already in the transcript, or sent from another window (mock builds only). */
const addPrompts = (page: Page, texts: string[], session = SESSION) =>
  page.evaluate(([id, all]) => (globalThis as unknown as { __micoldMock: Mock }).__micoldMock.addPrompts(id, all), [session, texts] as const);
const clearTranscript = (page: Page) => page.evaluate((id) => (globalThis as unknown as { __micoldMock: Mock }).__micoldMock.clearTranscript(id), SESSION);
const refuseNextPrompt = (page: Page) => page.evaluate(() => (globalThis as unknown as { __micoldMock: Mock }).__micoldMock.refuseNextPrompt());

const field = (page: Page) => page.getByLabel("Prompt", { exact: true });
const caret = (box: Locator) => box.evaluate((el) => (el as HTMLTextAreaElement).selectionStart);

/** Opens the first agent session, whose transcript holds `texts` and nothing else, with the keyboard in the prompt field. */
async function open(page: Page, texts: string[] = []): Promise<Locator> {
  await signIn(page);
  await clearTranscript(page);
  if (texts.length > 0) await addPrompts(page, texts);
  await page.getByTestId("session-row").first().click();
  const box = field(page);
  if (texts.length > 0) await expect(page.getByTestId("transcript-scroll")).toContainText(texts.at(-1)!.split("\n")[0]!);
  await box.click();
  return box;
}

async function send(box: Locator, text: string) {
  await box.fill(text);
  await box.press("Enter");
  await expect(box).toHaveValue("");
}

/** Presses each key and expects the field to hold the text beside it. */
async function presses(box: Locator, steps: [key: string, shown: string][]) {
  for (const [key, shown] of steps) {
    await box.press(key);
    await expect(box).toHaveValue(shown);
  }
}

/** Attaches a picture through the file picker. */
async function attach(page: Page) {
  const chooser = page.waitForEvent("filechooser");
  await page.getByTestId("composer-attach").click();
  await (await chooser).setFiles({ name: "a.png", mimeType: "image/png", buffer: Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) });
  await expect(page.getByTestId("composer-picture")).toHaveCount(1);
}

test.describe("US1: a sent message is recalled", () => {
  test("1, 2, 7: Up and Down step through the sent messages and stop at the oldest", async ({ page }) => {
    const box = await open(page);
    await presses(box, [["ArrowUp", ""]]);
    await send(box, "a");
    await send(box, "b");
    await presses(box, [
      ["ArrowUp", "b"],
      ["ArrowUp", "a"],
      ["ArrowUp", "a"],
      ["ArrowDown", "b"],
    ]);
  });

  test("3: a recalled message is edited and sent, and is then the newest", async ({ page }) => {
    const box = await open(page);
    await send(box, "a");
    await box.press("ArrowUp");
    await page.keyboard.type("2");
    await expect(box).toHaveValue("a2");
    await box.press("Enter");
    await presses(box, [
      ["ArrowUp", "a2"],
      ["ArrowUp", "a"],
    ]);
    await expect(page.getByTestId("transcript-scroll")).toContainText("Echo: a2");
  });

  test("4: the history is there after a reload", async ({ page }) => {
    await open(page, ["a", "b"]);
    await page.reload();
    await page.getByRole("button", { name: /GitHub/ }).click();
    await expect(page.getByTestId("overview-pane")).toBeVisible();
    // The mock forgets everything on a reload; a daemon does not.
    await addPrompts(page, ["a", "b"]);
    await page.getByTestId("session-row").first().click();
    await expect(page.getByTestId("transcript-scroll")).toContainText("b");
    const box = field(page);
    await box.click();
    await presses(box, [
      ["ArrowUp", "b"],
      ["ArrowUp", "a"],
    ]);
  });

  test("5: another session's messages are never shown", async ({ page }) => {
    const box = await open(page, ["a"]);
    await presses(box, [["ArrowUp", "a"]]);
    await page.getByTestId("session-row").filter({ hasText: "session 11" }).click();
    await expect(page.getByTestId("transcript-scroll")).toContainText("Hello from d1-p2-l1-s1");
    await expect(field(page)).toHaveValue("");
    await send(field(page), "other");
    await presses(field(page), [
      ["ArrowUp", "other"],
      ["ArrowUp", "Hello from d1-p2-l1-s1"],
      ["ArrowUp", "Hello from d1-p2-l1-s1"],
    ]);
  });

  test("6: a message sent with a picture is recalled without it", async ({ page }) => {
    const box = await open(page);
    await attach(page);
    await send(box, "look");
    await expect(page.getByTestId("transcript-scroll")).toContainText("Echo: look");
    await presses(box, [["ArrowUp", "look"]]);
    await expect(page.getByTestId("composer-picture")).toHaveCount(0);
  });

  test("8: a message of several lines is one step", async ({ page }) => {
    const box = await open(page, ["a", "b", "one\ntwo\nthree"]);
    await presses(box, [
      ["ArrowUp", "one\ntwo\nthree"],
      ["ArrowUp", "b"],
      ["ArrowDown", "one\ntwo\nthree"],
      ["ArrowUp", "b"],
      ["ArrowUp", "a"],
    ]);
  });
});

test.describe("US2: the draft is kept", () => {
  test("1, 2: Down ends on the draft and stays there", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await box.fill("dr");
    await presses(box, [
      ["ArrowUp", "b"],
      ["ArrowUp", "a"],
      ["ArrowDown", "b"],
      ["ArrowDown", "dr"],
      ["ArrowDown", "dr"],
    ]);
  });

  test("3, 6: pictures stay with the draft, and go with a recalled message that is sent", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await box.fill("dr");
    await attach(page);
    await box.click();
    await presses(box, [
      ["ArrowUp", "b"],
      ["ArrowDown", "dr"],
    ]);
    await expect(page.getByTestId("composer-picture")).toContainText("a.png");
    await presses(box, [["ArrowUp", "b"]]);
    await box.press("Enter");
    await expect(box).toHaveValue("");
    await expect(page.getByTestId("composer-picture")).toHaveCount(0);
    await presses(box, [["ArrowDown", ""]]);
  });

  test("4: an edited message keeps its edit while browsing", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await box.fill("dr");
    await presses(box, [["ArrowUp", "b"]]);
    await page.keyboard.type("2");
    await presses(box, [
      ["ArrowUp", "a"],
      ["ArrowDown", "b2"],
      ["ArrowDown", "dr"],
    ]);
  });

  test("5: a restored draft of several lines has its caret at the end, and Up moves it", async ({ page }) => {
    const draft = "one\ntwo\nthree";
    const box = await open(page, ["a", "b"]);
    await box.fill(draft);
    await box.press("ControlOrMeta+Home");
    await expect.poll(() => caret(box)).toBe(0);
    await presses(box, [
      ["ArrowUp", "b"],
      ["ArrowDown", draft],
    ]);
    expect(await caret(box)).toBe(draft.length);
    await presses(box, [["ArrowUp", draft]]);
    expect(await caret(box)).toBeGreaterThanOrEqual("one\n".length);
    expect(await caret(box)).toBeLessThanOrEqual("one\ntwo".length);
  });

  test("7: a refused message stays in the field, and Down still reaches the draft", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await box.fill("dr");
    await presses(box, [["ArrowUp", "b"]]);
    await refuseNextPrompt(page);
    await box.press("Enter");
    await expect(page.getByRole("alert")).toBeVisible();
    await expect(box).toHaveValue("b");
    await presses(box, [["ArrowDown", "dr"]]);
  });

  test("8: a message that arrives while browsing does not shift the steps", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await presses(box, [["ArrowUp", "b"]]);
    await addPrompts(page, ["see c"]);
    await expect(page.getByTestId("transcript-scroll")).toContainText("see c");
    await presses(box, [
      ["ArrowUp", "a"],
      ["ArrowDown", "b"],
      ["ArrowDown", ""],
      ["ArrowUp", "see c"],
    ]);
  });
});

test.describe("US3: the arrows keep their other jobs", () => {
  test("1: Up walks a draft of three lines before the history", async ({ page }) => {
    const draft = "one\ntwo\nthree";
    const box = await open(page, ["a", "b"]);
    await box.fill(draft);
    await presses(box, [
      ["ArrowUp", draft],
      ["ArrowUp", draft],
    ]);
    expect(await caret(box)).toBeLessThanOrEqual("one".length);
    await presses(box, [["ArrowUp", "b"]]);
  });

  test("2: Up walks the lines a long draft wraps over", async ({ page }) => {
    const draft = "word ".repeat(80).trim();
    const box = await open(page, ["a", "b"]);
    await box.fill(draft);
    await box.press("ArrowUp");
    await expect(box).toHaveValue(draft);
    const first = await caret(box);
    expect(first).toBeLessThan(draft.length);
    expect(first).toBeGreaterThan(0);
    for (let i = 0; i < 20 && (await box.inputValue()) === draft; i++) await box.press("ArrowUp");
    await expect(box).toHaveValue("b");
  });

  test("where a draft wraps, Up moves the caret first and then recalls", async ({ page }) => {
    const draft = "x".repeat(300);
    const box = await open(page, ["a", "b"]);
    await box.fill(draft);
    await box.evaluate((el) => (el as HTMLTextAreaElement).setSelectionRange(3, 3));
    await box.press("End");
    const wrap = await caret(box);
    expect(wrap).toBeGreaterThan(3);
    expect(wrap).toBeLessThan(draft.length);
    await presses(box, [["ArrowUp", draft]]);
    expect(await caret(box)).toBeLessThan(wrap);
    await presses(box, [["ArrowUp", "b"]]);
  });

  test("3: Down walks a recalled message once the caret was moved in it", async ({ page }) => {
    const long = "one\ntwo\nthree";
    const box = await open(page, ["a", long]);
    await presses(box, [
      ["ArrowUp", long],
      ["ArrowLeft", long],
      ["ArrowUp", long],
      ["ArrowUp", long],
    ]);
    expect(await caret(box)).toBeLessThanOrEqual("one".length);
    await presses(box, [["ArrowDown", long]]);
    expect(await caret(box)).toBeGreaterThan("one".length);
    expect(await caret(box)).toBeLessThanOrEqual("one\ntwo".length);
  });

  test("a recalled message that wraps is walked too once the caret was moved in it", async ({ page }) => {
    const long = "x".repeat(300);
    const box = await open(page, ["a", long]);
    await presses(box, [
      ["ArrowUp", long],
      ["ArrowLeft", long],
      ["ArrowUp", long],
    ]);
    const above = await caret(box);
    expect(above).toBeLessThan(long.length - 1);
    await presses(box, [["ArrowDown", long]]);
    expect(await caret(box)).toBeGreaterThan(above);
  });

  test("4: the open command list keeps the arrows", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await page.keyboard.type("/co");
    await expect(page.getByTestId("command-palette")).toBeVisible();
    // Enter fills in the highlighted command: the first is /compact, the next one /context.
    await presses(box, [
      ["ArrowDown", "/co"],
      ["Enter", "/context "],
    ]);
    await box.fill("/co");
    await presses(box, [
      ["ArrowDown", "/co"],
      ["ArrowUp", "/co"],
      ["Enter", "/compact "],
    ]);
  });

  test("5: a recalled command does not open the list, typing does", async ({ page }) => {
    const box = await open(page, ["a"]);
    await page.keyboard.type("/compact");
    await box.press("Escape");
    await box.press("Enter");
    await expect(box).toHaveValue("");
    await presses(box, [["ArrowUp", "/compact"]]);
    await expect(page.getByTestId("command-palette")).toHaveCount(0);
    await presses(box, [
      ["ArrowUp", "a"],
      ["ArrowDown", "/compact"],
      ["Backspace", "/compac"],
    ]);
    await expect(page.getByTestId("command-palette")).toBeVisible();
  });

  test("6: the arrows of an IME are its own", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    for (const key of ["ArrowUp", "ArrowDown"]) {
      const kept = await box.evaluate((el, k) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, isComposing: true })), key);
      expect(kept).toBe(true);
      await expect(box).toHaveValue("");
    }
    await presses(box, [["ArrowUp", "b"]]);
  });

  test("7: an arrow with a modifier recalls nothing, nor does one with text selected", async ({ page }) => {
    const box = await open(page, ["a", "b"]);
    await presses(
      box,
      ["Shift", "Control", "Alt", "Meta"].map((mod) => [`${mod}+ArrowUp`, ""]),
    );
    await box.fill("dr");
    await box.selectText();
    await presses(box, [
      ["ArrowUp", "dr"],
      ["ArrowUp", "b"],
    ]);
  });
});
