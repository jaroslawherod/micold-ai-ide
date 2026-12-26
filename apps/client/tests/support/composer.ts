// Focuses the composer's prompt field.
import { act, fireEvent, screen } from "@testing-library/react-native";

export async function focusPrompt() {
  await act(async () => fireEvent(screen.getByTestId("composer-input"), "focus"));
}
