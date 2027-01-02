// #2061 T266 (FR-040, D16 item 3): the "Raw events" toggle opens the transcript again with
// `raw`, shows thinking and the CLI's raw lines (collapsed), and hides them again when turned off.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, projectId, sessionId, type ContentEntry, type TranscriptEvent, type TranscriptOptions } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDetails, WithBar } from "../../../support/bar";
import { renderWithApi } from "../../../support/renderWithApi";

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

/** A mock whose transcript events the test sends; `opens` records each open's options. */
function scripted() {
  const mock = createMockApi();
  const listeners = new Set<(e: TranscriptEvent) => void>();
  const opens: (TranscriptOptions | undefined)[] = [];
  mock.api.orchestrator.openTranscript = (_ref, options) => {
    opens.push(options);
    listeners.clear();
    return {
      close: () => undefined,
      onEvent: (cb) => {
        listeners.add(cb);
        return () => listeners.delete(cb);
      },
    };
  };
  const send = (e: TranscriptEvent) => act(async () => [...listeners].forEach((cb) => cb(e)));
  return { mock, opens, send };
}

async function show(mock: ReturnType<typeof createMockApi>, id = ref.session) {
  const { view } = renderWithApi(<WithBar><TranscriptView daemon={ref.daemon} project={ref.project} sessionId={id} /></WithBar>, mock);
  await view;
  await act(async () => {});
  await openDetails();
}

const flip = (value: boolean, name = "Raw events") => act(async () => fireEvent(screen.getByRole("switch", { name }), "valueChange", value));
const e = (seq: number, kind: ContentEntry["kind"], text: string, role: ContentEntry["role"] = "assistant"): ContentEntry => ({ seq, role, kind, text });

describe("raw events in the transcript", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("opens without raw, then again with it when the toggle is turned on, and back off", async () => {
    const { mock, opens, send } = scripted();
    await show(mock);
    expect(screen.getByRole("switch", { name: "Raw events" }).props.value).toBe(false);
    expect(opens).toEqual([{ raw: false, tail: 200 }]);
    await send({ type: "opened", entries: [e(1, "text", "hi")] });
    await flip(true);
    expect(opens).toEqual([{ raw: false, tail: 200 }, { raw: true, tail: 200 }]);
    await send({ type: "opened", entries: [e(1, "raw", '{"type":"system","subtype":"init"}', "system"), e(2, "thinking", "pondering"), e(3, "text", "hi")] });
    expect(screen.getByText("pondering")).toBeTruthy();
    expect(screen.getByText(/Thinking/)).toBeTruthy();
    expect(screen.getByText("Raw event")).toBeTruthy();
    // A raw line starts collapsed, as a tool call does.
    expect(screen.queryByText('{"type":"system","subtype":"init"}')).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show details" })));
    expect(screen.getByText('{"type":"system","subtype":"init"}')).toBeTruthy();
    await flip(false);
    expect(opens).toEqual([{ raw: false, tail: 200 }, { raw: true, tail: 200 }, { raw: false, tail: 200 }]);
    await send({ type: "opened", entries: [e(1, "text", "hi")] });
    expect(screen.queryByText("pondering")).toBeNull();
  });

  it("shows the mock's thinking and init line only with the toggle on (the mock API end to end)", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    await show(mock, s.id);
    expect(screen.getByText("Hello. What shall we do?")).toBeTruthy();
    expect(screen.queryByText(/Thinking/)).toBeNull();
    await flip(true);
    await act(async () => {});
    expect(screen.getByText("The user says hello; ask what to do.")).toBeTruthy();
    expect(screen.getByText("Raw event")).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { mock, send } = scripted();
    await show(mock);
    await flip(true, "Surowe zdarzenia");
    await send({ type: "opened", entries: [e(1, "raw", "{}", "system"), e(2, "thinking", "hm")] });
    expect(screen.getByText(/Myślenie/)).toBeTruthy();
    expect(screen.getByText(/Surowe zdarzenie/)).toBeTruthy();
  });
});
