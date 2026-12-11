// Jest helper for the composer's prompt field (2296 FR-005).
import { act, fireEvent, screen } from "@testing-library/react-native";

export async function focusPrompt() {
  await act(async () => fireEvent(screen.getByTestId("composer-input"), "focus"));
}
