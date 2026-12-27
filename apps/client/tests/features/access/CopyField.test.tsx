// #1729 T035 (FR-021): CopyField copies through the clipboard helper and says when the browser refused.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { CopyField } from "../../../src/features/access/CopyField";
import * as clipboard from "../../../src/platform/clipboard";
import { renderWithApi } from "../../support/renderWithApi";

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

describe("CopyField", () => {
  afterEach(() => jest.restoreAllMocks());

  it("shows the value and copies it", async () => {
    const copy = jest.spyOn(clipboard, "copyText").mockResolvedValue(true);
    const { view } = renderWithApi(<CopyField testID="f" label="Token" value="mce_secret" />);
    await view;
    expect(screen.getByTestId("f-value")).toHaveTextContent("mce_secret");
    expect(screen.queryByTestId("f-status")).toBeNull();
    await press(screen.getByRole("button", { name: "Copy Token" }));
    expect(copy).toHaveBeenCalledWith("mce_secret");
    expect(screen.getByTestId("f-status")).toHaveTextContent("Copied.");
  });

  it("asks the user to copy by hand when the clipboard and the fallback both fail", async () => {
    jest.spyOn(clipboard, "copyText").mockResolvedValue(false);
    const { view } = renderWithApi(<CopyField testID="f" label="Command" value="micold-daemon enroll" />);
    await view;
    await press(screen.getByRole("button", { name: "Copy Command" }));
    expect(screen.getByTestId("f-status")).toHaveTextContent(/Select the text and copy it yourself/);
    expect(screen.getByTestId("f-value")).toHaveTextContent("micold-daemon enroll");
  });
});
