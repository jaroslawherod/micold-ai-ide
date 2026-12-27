// #2061 M5g1: the window reports the session it has in view to the orchestrator, only while it has
// focus and the session's daemon is online, and withdraws the report when the session is left.
import React from "react";
import { act } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useViewReport } from "../../../../src/features/sessions/attention/useViewReport";
import { renderWithApi } from "../../../support/renderWithApi";

const daemon = "d1" as DaemonId;
const session = "s1" as SessionId;

function Probe({ online = true }: { online?: boolean }) {
  useViewReport(daemon, session, online);
  return null;
}

// The component project has no DOM: a window and a document of their own stand in for the browser's.
let hasFocus = true;
const fake = { window: new EventTarget(), document: Object.assign(new EventTarget(), { visibilityState: "visible", documentElement: {}, hasFocus: () => hasFocus }) };
beforeEach(() => {
  hasFocus = true;
  Object.assign(globalThis, fake);
});
afterEach(() => {
  jest.restoreAllMocks();
  for (const key of Object.keys(fake)) delete (globalThis as Record<string, unknown>)[key];
});

async function rendered(online = true) {
  const mock = createMockApi();
  const report = jest.spyOn(mock.api.orchestrator, "reportView");
  const { view } = renderWithApi(<Probe online={online} />, mock);
  return { report, view: await view };
}

describe("useViewReport", () => {
  it("reports the session while the window has focus, and withdraws it on unmount", async () => {
    const { report, view } = await rendered();
    expect(report).toHaveBeenLastCalledWith({ daemon, session });
    await view.unmount();
    expect(report).toHaveBeenLastCalledWith(null);
  });

  it("reports nothing while the window has no focus, and reports when it gains it", async () => {
    hasFocus = false;
    const { report } = await rendered();
    expect(report).not.toHaveBeenCalled();
    hasFocus = true;
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(report).toHaveBeenLastCalledWith({ daemon, session });
    hasFocus = false;
    await act(async () => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(report).toHaveBeenLastCalledWith(null);
  });

  it("reports nothing while the session's daemon is not online", async () => {
    const { report } = await rendered(false);
    expect(report).not.toHaveBeenCalled();
  });

  it("does not let a refused report break the view", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "reportView").mockRejectedValue(new Error("refused"));
    const { view } = renderWithApi(<Probe />, mock);
    await view;
  });
});
