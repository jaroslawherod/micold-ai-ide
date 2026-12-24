// #2061 T026: the native build has no xterm; it says the terminal is web only, in en and pl.
import React from "react";
import { screen } from "@testing-library/react-native";
import { daemonId } from "@micold/protocol";
import { TerminalView } from "../../../../src/features/sessions/terminal/TerminalView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

describe("TerminalView (native)", () => {
  it.each([
    ["en", "The terminal is available in the web client only."],
    ["pl", "Terminal jest dostępny tylko w kliencie webowym."],
  ] as const)("says it is web only in %s", async (locale, text) => {
    localeStore.getState().setLocale(locale);
    const { view } = renderWithApi(<TerminalView daemon={daemonId("d1")} sessionId={"s9" as never} />);
    await view;
    expect(screen.getByText(text)).toBeTruthy();
  });
});
