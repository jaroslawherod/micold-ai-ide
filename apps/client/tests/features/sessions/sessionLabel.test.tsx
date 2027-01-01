// #2061 T033 (FR-013): the sidebar label is a session's display name, else its label, else a
// translated "Untitled session"; en and pl.
import React from "react";
import { screen } from "@testing-library/react-native";
import { locationId, sessionId, type Session } from "@micold/protocol";
import { SessionRowContent } from "../../../src/features/platform/sidebar/LocationRow";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";

const session = (over: Partial<Session>): Session => ({
  id: sessionId("s1"),
  locationId: locationId("p#wt"),
  name: "",
  kind: "terminal",
  state: "working",
  ...over,
});

async function rowLabel(s: Session) {
  const { view } = renderWithApi(<SessionRowContent row={{ key: s.id as string, session: s }} />);
  await view;
  return screen.getByTestId("session-name");
}

describe("session label precedence", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the display name first", async () => {
    expect(await rowLabel(session({ name: "label", displayName: "mine" }))).toHaveTextContent(/mine/);
  });

  it("falls back to the label", async () => {
    expect(await rowLabel(session({ name: "label" }))).toHaveTextContent(/label/);
  });

  it("falls back to a translated untitled label", async () => {
    expect(await rowLabel(session({}))).toHaveTextContent(/Untitled session/);
  });

  it("translates the untitled label", async () => {
    localeStore.getState().setLocale("pl");
    expect(await rowLabel(session({}))).toHaveTextContent(/Sesja bez nazwy/);
  });
});
