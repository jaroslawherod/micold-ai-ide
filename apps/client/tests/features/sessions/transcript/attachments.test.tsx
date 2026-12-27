// #2061 T059, T060: usage and subagents in the transcript header; pictures picked for a prompt,
// checked against the daemon's limits and sent as `images`, with translated refusals.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, sessionId, type PromptImage, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { Composer } from "../../../../src/features/sessions/transcript/Composer";
import { admitPicture, MAX_IMAGE_BYTES, MAX_IMAGES_PER_MESSAGE, type Picture } from "../../../../src/features/sessions/transcript/attachments";
import { usageOf } from "../../../../src/features/sessions/transcript/usage";
import type { PickedFile } from "../../../../src/platform/files";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDetails, WithBar } from "../../../support/bar";
import { renderWithApi } from "../../../support/renderWithApi";
import { status } from "../../../support/entries";

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };
const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2]);
const settle = () =>
  act(async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });

describe("usage", () => {
  it("sums the turns' tokens and keeps the last reported cost", () => {
    expect(usageOf([status(1)])).toBeNull();
    expect(usageOf([status(1, { input_tokens: 10, output_tokens: 2, cost_usd: 0.1 }), status(2, { input_tokens: 5 }), status(3, { output_tokens: 1, cost_usd: 0.3 })])).toEqual({ inputTokens: 15, outputTokens: 3, costUsd: 0.3 });
    expect(usageOf([status(1, { input_tokens: 1 })])).toEqual({ inputTokens: 1, outputTokens: 0 });
  });
});

describe("admitPicture", () => {
  const held = (n: number, size = 1): Picture[] => Array.from({ length: n }, (_, i) => ({ name: `${i}.png`, size, data: "" }));
  it("admits a picture by its bytes, whatever its name", () => {
    const a = admitPicture([], "shot.txt", PNG);
    expect(a.ok && a.picture).toEqual({ name: "shot.txt", size: PNG.length, data: "iVBORw0KGgoBAg==" });
    for (const bytes of [new Uint8Array([0xff, 0xd8, 0xff, 0]), new TextEncoder().encode("GIF89a.."), new TextEncoder().encode("RIFF0000WEBPVP8 ")]) {
      expect(admitPicture([], "x", bytes).ok).toBe(true);
    }
  });
  it("refuses what is not a picture, too large, one too many, or past the prompt's total", () => {
    const refusal = (a: ReturnType<typeof admitPicture>) => (a.ok ? null : a.refusal);
    expect(refusal(admitPicture([], "notes.txt", new TextEncoder().encode("hello")))).toBe("attach.notPicture");
    const big = new Uint8Array(MAX_IMAGE_BYTES + 1);
    big.set(PNG);
    expect(refusal(admitPicture([], "big.png", big))).toBe("attach.tooLarge");
    expect(refusal(admitPicture(held(MAX_IMAGES_PER_MESSAGE), "one.png", PNG))).toBe("attach.tooMany");
    expect(refusal(admitPicture(held(3, 3_500_000), "one.png", PNG))).toBe("attach.messageTooLarge");
  });
});

function scripted() {
  const mock = createMockApi();
  const listeners = new Set<(e: TranscriptEvent) => void>();
  mock.api.orchestrator.openTranscript = () => ({
    close: () => undefined,
    onEvent: (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  });
  const send = (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e)));
  return { mock, send };
}

describe("transcript header", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows usage and the subagent rows, in English and Polish", async () => {
    const { mock, send } = scripted();
    const agents = [
      { id: "a1", agentType: "Explore", running: true },
      { id: "a2", running: false },
    ];
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} agents={agents} /></WithBar>, mock);
    await view;
    await send({ type: "opened", entries: [status(1, { input_tokens: 1200, output_tokens: 300, cost_usd: 0.0125 })] });
    await openDetails();
    expect(screen.getByTestId("transcript-usage")).toHaveTextContent("1,200 input tokens, 300 output tokens · $0.01 · 0 tool calls · 0 subagents");
    expect(screen.getAllByTestId("agent-row").map((r) => within(r).getByText(/./).props.children)).toEqual(["Explore, running", "Agent, finished"]);
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getByTestId("transcript-usage")).toHaveTextContent(/Tokeny wejściowe: 1\s?200, wyjściowe: 300/);
    expect(screen.getAllByTestId("agent-row").map((r) => within(r).getByText(/./).props.children)).toEqual(["Explore, w toku", "Agent, zakończony"]);
  });

  it("shows the state and counts in the bar before any usage, and no usage figures", async () => {
    const { mock, send } = scripted();
    const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} sessionState="working" /></WithBar>, mock);
    await view;
    await send({ type: "opened", entries: [status(1)] });
    expect(screen.getByText("Running")).toBeTruthy();
    expect(screen.getByTestId("bar-figures")).toHaveTextContent("0 tool calls");
    await openDetails();
    expect(screen.getByTestId("transcript-usage")).toHaveTextContent("0 tool calls · 0 subagents");
    expect(screen.getByRole("switch", { name: "Raw events" })).toBeTruthy();
  });
});

describe("composer pictures", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  async function composer(files: PickedFile[], result: () => Promise<void> = async () => undefined) {
    const mock = createMockApi();
    const sent: { text: string; images?: PromptImage[] }[] = [];
    mock.api.orchestrator.sendPrompt = async (_ref, text, images) => {
      sent.push({ text, images });
      return result();
    };
    const { view } = renderWithApi(<Composer daemon={ref.daemon} sessionId={ref.session} enabled connected pickFiles={async () => files} />, mock);
    await view;
    await act(async () => fireEvent.press(screen.getByTestId("composer-attach")));
    await settle();
    return sent;
  }

  it("attaches picked pictures, sends them as images, and clears them once sent", async () => {
    const sent = await composer([{ name: "a.png", bytes: PNG }]);
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "look"));
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    await settle();
    expect(sent).toEqual([{ text: "look", images: [{ name: "a.png", data: "iVBORw0KGgoBAg==" }] }]);
    expect(screen.queryByTestId("composer-picture")).toBeNull();
  });

  it("refuses a file that is not a picture with a translated line, and keeps the rest", async () => {
    await composer([
      { name: "a.png", bytes: PNG },
      { name: "notes.txt", bytes: new TextEncoder().encode("hi") },
    ]);
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
    expect(screen.getByTestId("composer-attach-refused")).toHaveTextContent("notes.txt was not attached: it is not a PNG, JPEG, GIF or WebP picture.");
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getByTestId("composer-attach-refused")).toHaveTextContent("Nie dołączono notes.txt: to nie jest obraz PNG, JPEG, GIF ani WebP.");
  });

  it("keeps the pictures and says why when the daemon refuses them", async () => {
    await composer([{ name: "a.png", bytes: PNG }], async () => {
      throw new ApiError("refused", "attachment_refused");
    });
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "look"));
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    await settle();
    expect(screen.getByText(/A picture was refused: it is not a picture or passes the size limits\./)).toBeTruthy();
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
  });

  it("does not send twice after a remount while a send is in flight, and brings no sent picture back (#2989)", async () => {
    const mock = createMockApi();
    let sends = 0;
    let accept: () => void = () => undefined;
    mock.api.orchestrator.sendPrompt = () => {
      sends += 1;
      return new Promise<void>((resolve) => (accept = resolve));
    };
    let files: PickedFile[] = [{ name: "a.png", bytes: PNG }];
    const box = <Composer daemon={ref.daemon} sessionId={ref.session} enabled connected pickFiles={async () => files} />;
    const attach = async () => {
      await act(async () => fireEvent.press(screen.getByTestId("composer-attach")));
      await settle();
    };
    await renderWithApi(box, mock).view;
    await attach();
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "look"));
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    await screen.unmount();
    await renderWithApi(box, mock).view;
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    expect(sends).toBe(1);
    await act(async () => accept());
    files = [{ name: "b.png", bytes: PNG }];
    await attach();
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
    expect(screen.getByTestId("composer-picture")).toHaveTextContent(/b\.png/);
  });

  it("removes a picture from the draft with its close button", async () => {
    await composer([{ name: "a.png", bytes: PNG }]);
    await act(async () => fireEvent.press(screen.getByLabelText("Remove a.png")));
    expect(screen.queryByTestId("composer-picture")).toBeNull();
  });
});
