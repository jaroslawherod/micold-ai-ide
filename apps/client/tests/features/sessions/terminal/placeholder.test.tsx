// 2174 T025 (US8 scenario 4, FR-029): the web terminal sits in a framed surface whose placeholder says
// "Connecting…" until the stream opens, "No output yet" while open and empty, and the connection's
// error when it is refused; the first output removes it.
import { act, screen } from "@testing-library/react-native";
import { localeStore } from "../../../../src/i18n/localeStore";
import { bytes, mount } from "../../../support/terminal";

jest.mock("@xterm/xterm", () => ({ Terminal: jest.fn(() => require("../../../support/terminal").mockTerm) }));
jest.mock("@xterm/addon-fit", () => ({ FitAddon: jest.fn(() => require("../../../support/terminal").mockFit) }));
jest.mock("@xterm/addon-unicode11", () => ({ Unicode11Addon: jest.fn(() => ({})) }));
jest.mock("@xterm/addon-web-links", () => ({ WebLinksAddon: jest.fn((handler: unknown) => ({ handler })) }));

const opened = { type: "opened", epoch: 1, start: 0, pos: 0 } as const;
const placeholder = () => screen.queryByTestId("terminal-placeholder");

describe("terminal placeholder", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("frames the terminal in a surface", async () => {
    await mount();
    expect(screen.getByTestId("terminal-frame")).toBeTruthy();
  });

  it("says Connecting… until the stream opens", async () => {
    await mount();
    expect(placeholder()).toHaveTextContent("Connecting…");
  });

  it("says No output yet once open and empty", async () => {
    const { send } = await mount();
    await send(opened);
    expect(placeholder()).toHaveTextContent("No output yet");
  });

  it("shows the connection's error when the stream is refused", async () => {
    const { send } = await mount();
    await send({ type: "refused", reason: "not_found" });
    expect(placeholder()).toHaveTextContent("The daemon refused: that item no longer exists.");
  });

  it("goes away with the first output, also when the retained output arrives on open", async () => {
    const { send } = await mount();
    await send(opened);
    await send({ type: "output", epoch: 1, pos: 0, data: bytes("$ ") });
    expect(placeholder()).toBeNull();
    await act(async () => {});
    expect(placeholder()).toBeNull();
  });

  it("shows again when a reset empties the screen, until new output", async () => {
    const { send } = await mount();
    await send(opened);
    await send({ type: "output", epoch: 1, pos: 0, data: bytes("$ ") });
    expect(placeholder()).toBeNull();
    await send({ type: "reset", epoch: 2, pos: 0 });
    expect(placeholder()).toHaveTextContent("No output yet");
    await send({ type: "output", epoch: 2, pos: 0, data: bytes("$ ") });
    expect(placeholder()).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { send } = await mount();
    expect(placeholder()).toHaveTextContent("Łączenie…");
    await send(opened);
    expect(placeholder()).toHaveTextContent("Brak danych wyjściowych");
  });
});
