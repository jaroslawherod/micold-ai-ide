// Sidebar tree helpers (2174 M4a): the tree opens only daemons, projects and `default` rows, and a
// project's Setup and Forget sit in its overflow menu.
import { act, fireEvent, screen } from "@testing-library/react-native";

type Row = { props: Record<string, unknown> };
const collapsed = (r: Row) =>
  (r.props.accessibilityState as { expanded?: boolean } | undefined)
    ?.expanded === false;

/** Opens every closed row of the sidebar tree, as Right on each would. */
export async function expandTree(): Promise<void> {
  for (let i = 0; i < 20; i += 1) {
    const rows = [
      ...screen.queryAllByTestId("project-section"),
      ...screen.queryAllByTestId("location-row"),
      ...screen.queryAllByTestId("daemon-row"),
    ].filter(collapsed);
    if (rows.length === 0) return;
    for (const r of rows)
      await act(async () =>
        fireEvent(r as never, "keyDown", {
          nativeEvent: { key: "ArrowRight" },
          preventDefault: () => {},
        }),
      );
  }
}

/** Opens project `nth`'s overflow menu and picks `id` (`project-setup-action`, `forget-project-action`). */
export async function projectAction(id: string, nth = 0): Promise<void> {
  await act(async () =>
    fireEvent.press(screen.getAllByTestId("project-actions")[nth]!),
  );
  await act(async () => fireEvent.press(screen.getByTestId(id)));
}
