// The refocus useMenuOverlay shares with ChoiceChip, OverflowMenu and SelectField: closing the menu
// puts the keyboard back on the anchor, unless the pick pushed an overlay (the Bypass confirmation).
import React from "react";
import { Pressable, Text } from "react-native";
import { act, fireEvent, render, screen } from "@testing-library/react-native";
import { useMenuOverlay } from "../../src/components/useMenuOverlay";
import { push } from "../../src/platform/dialogStack";

function Harness({ focus, pushOnClose }: { focus: () => void; pushOnClose?: boolean }) {
  const { open, setOpen, anchorRef } = useMenuOverlay<{ focus(): void }>();
  anchorRef.current = { focus };
  return (
    <>
      <Pressable testID="open" onPress={() => setOpen(true)}><Text>open</Text></Pressable>
      <Pressable
        testID="pick"
        onPress={() => {
          setOpen(false);
          if (pushOnClose) push({ onDismiss: () => {} });
        }}
      >
        <Text>{open ? "open now" : "closed"}</Text>
      </Pressable>
    </>
  );
}

async function openThenPick() {
  await act(async () => fireEvent.press(screen.getByTestId("open")));
  await act(async () => fireEvent.press(screen.getByTestId("pick")));
}

describe("useMenuOverlay refocus", () => {
  it("returns the focus to the anchor after the menu closes", async () => {
    const focus = jest.fn();
    await render(<Harness focus={focus} />);
    await openThenPick();
    expect(focus).toHaveBeenCalledTimes(1);
  });

  it("does not refocus when the pick pushed an overlay", async () => {
    const focus = jest.fn();
    await render(<Harness focus={focus} pushOnClose />);
    await openThenPick();
    expect(focus).not.toHaveBeenCalled();
  });
});
