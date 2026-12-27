// 2296 T023 (FR-005, FR-010): the arrow is always there; the chevron and its menu only with several options.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { SplitSendButton } from "../../../../src/features/sessions/transcript/SplitSendButton";
import { renderWithApi } from "../../../support/renderWithApi";

const one = [{ id: "send", label: "Send" }];
const two = [...one, { id: "queue", label: "Queue" }];

async function show(props: Partial<React.ComponentProps<typeof SplitSendButton>>, onSend = jest.fn()) {
  const { view } = renderWithApi(<SplitSendButton options={one} onSend={onSend} label="Send" optionsLabel="Send options" {...props} />);
  await view;
  return onSend;
}

describe("SplitSendButton", () => {
  it("sends the first option with the arrow and hides the chevron for one option", async () => {
    const onSend = await show({});
    expect(screen.queryByTestId("composer-send-options")).toBeNull();
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    expect(onSend).toHaveBeenCalledWith("send");
  });

  it("shows the chevron with several options and sends the picked one", async () => {
    const onSend = await show({ options: two });
    await act(async () => fireEvent.press(screen.getByTestId("composer-send-options")));
    await act(async () => fireEvent.press(screen.getByTestId("composer-send-queue")));
    expect(onSend).toHaveBeenCalledWith("queue");
  });

  it.each([{ busy: true }, { disabled: true }])("does not send while %p", async (state) => {
    const onSend = await show(state);
    await act(async () => fireEvent.press(screen.getByTestId("composer-send")));
    expect(onSend).not.toHaveBeenCalled();
    expect(screen.getByTestId("composer-send")).toBeDisabled();
  });
});
