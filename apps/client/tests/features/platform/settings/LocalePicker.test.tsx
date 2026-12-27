import React from "react";
import { fireEvent, render, screen } from "@testing-library/react-native";
import { Text } from "react-native";
import { PaperProvider } from "react-native-paper";
import { LANGUAGE_NAMES, LocalePicker } from "../../../../src/features/platform/settings/LocalePicker";
import { IntlProvider, useT } from "../../../../src/i18n/IntlProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { buildTheme } from "../../../../src/theme/buildTheme";

function Heading() {
  const t = useT();
  return <Text>{t("app.tagline")}</Text>;
}

function renderPicker() {
  return render(
    <PaperProvider theme={buildTheme("light")}>
      <IntlProvider>
        <LocalePicker />
        <Heading />
      </IntlProvider>
    </PaperProvider>,
  );
}

describe("LocalePicker", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
  });

  it("is a group named by the catalog and lists every available locale", async () => {
    await renderPicker();
    expect(screen.getByRole("radiogroup", { name: "Language" })).toBeTruthy();
    for (const name of ["English", "Polski"]) expect(screen.getByText(name)).toBeTruthy();
  });

  it("switches the text without a reload and writes the preference", async () => {
    await renderPicker();
    expect(screen.getByText("Your coding sessions, in the browser.")).toBeTruthy();
    await fireEvent.press(screen.getByRole("radio", { name: "Polski" }));
    expect(screen.getByText("Twoje sesje kodowania, w przeglądarce.")).toBeTruthy();
    expect(screen.getByRole("radiogroup", { name: "Język" })).toBeTruthy();
    expect(window.localStorage.getItem("micold.locale")).toBe("pl");
  });

  it("marks the current locale as checked", async () => {
    await renderPicker();
    expect(screen.getByRole("radio", { name: "English" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Polski" })).not.toBeChecked();
  });

  // 2174 T065 (FR-015, US4 scenario 3): each language is named in its own language, in every locale.
  it("names each language in its own language whatever the locale", async () => {
    localeStore.getState().setLocale("pl");
    await renderPicker();
    expect(screen.getByRole("radio", { name: "English" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "Polski" })).toBeTruthy();
  });

  it("takes the names from a fixed table, never the catalog (so the pseudo locale leaves them alone)", () => {
    expect(LANGUAGE_NAMES).toMatchObject({ en: "English", pl: "Polski" });
    expect(Object.keys(LANGUAGE_NAMES)).toEqual(expect.arrayContaining(["en", "pl", "pseudo"]));
  });

  it("makes every option focusable for the keyboard", async () => {
    await renderPicker();
    for (const radio of screen.getAllByRole("radio")) {
      expect(radio.props.accessible).not.toBe(false);
      expect(radio.props.disabled).toBeFalsy();
    }
  });
});
