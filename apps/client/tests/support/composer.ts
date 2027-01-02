// The message box: its form (3030), the narrow form's "+" menu, and the focus of its field. A test renders the wide form:
// the window of the tests is 750 px wide, which stands in until the box is measured.
import { act, fireEvent, screen } from "@testing-library/react-native";

/** Lays the message box out `width` px wide: 360 is a phone's, with "+". */
export async function boxWidth(width: number) {
  await act(async () => fireEvent(screen.getByTestId("composer-box"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width, height: 104 } } }));
}

/** Picks from "+", `item` and, for mode and effort, one of its choices. */
export async function pickFromComposerMenu(item: string, choice?: string) {
  await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
  await act(async () => fireEvent.press(screen.getByTestId(item)));
  if (choice !== undefined) await act(async () => fireEvent.press(screen.getByTestId(`${item}-${choice}`)));
}

export async function focusPrompt() {
  await act(async () => fireEvent(screen.getByTestId("composer-input"), "focus"));
}

/** Opens the indicator's menu at one choice's options (#3521). */
export async function openChoice(choice: "model" | "effort" | "mode") {
  await act(async () => fireEvent.press(screen.getByTestId("composer-menu")));
  await act(async () => fireEvent.press(screen.getByTestId(`composer-menu-${choice}`)));
}
