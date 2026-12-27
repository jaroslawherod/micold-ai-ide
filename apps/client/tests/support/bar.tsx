// The top bar around a component that publishes to it (3069): a header test renders its subject here.
import React, { type ReactElement, type ReactNode } from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { BarProvider } from "../../src/features/platform/shell/barSlot";
import { ContextBar } from "../../src/features/platform/shell/ContextBar";

const nothing = () => {};

export function WithBar({ children }: { children: ReactNode }): ReactElement {
  return (
    <BarProvider>
      <ContextBar title="Micold" home={{ label: "Micold home", onPress: nothing }} navigation={{ label: "Hide navigation", onPress: nothing }} onSettings={nothing} onSignOut={nothing} />
      {children}
    </BarProvider>
  );
}

/** Opens the bar's details panel, where the run's figures and switches are (FR-006). */
export const openDetails = () => act(async () => void fireEvent.press(screen.getByTestId("bar-details")));
