// A board card's actions are in its one menu (3069 FR-205): a test opens it before it looks for one.
import { act, fireEvent, screen } from "@testing-library/react-native";

const ACTION = /^task-(?:up|down|cancel|dependency|approve|changes|reject|retry|hold|resume|first|unfirst|plan|open|restart|steps)-(.+)$/;

/** Opens the menu of the card of task `id`; a card that offers nothing has none. */
export async function openTaskMenu(id: string): Promise<void> {
  const button = screen.queryByTestId(`task-menu-${id}`);
  if (button) await act(async () => void fireEvent.press(button));
}

/** Presses `testID`; for an action of a card, through the card's menu. */
export async function pressThroughMenu(testID: string): Promise<void> {
  const id = ACTION.exec(testID)?.[1];
  if (id !== undefined && !screen.queryByTestId(testID)) await openTaskMenu(id);
  await act(async () => void fireEvent.press(screen.getByTestId(testID)));
}
