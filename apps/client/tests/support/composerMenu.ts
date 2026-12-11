// Opens the composer's "+" menu and picks one of its items (2296 FR-005), and focuses the prompt field.
import { act, fireEvent, screen } from "@testing-library/react-native";

export async function pickFromComposerMenu(item: string) {
  await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
  await act(async () => fireEvent.press(screen.getByTestId(item)));
}

export async function focusPrompt() {
  await act(async () => fireEvent(screen.getByTestId("composer-input"), "focus"));
}
