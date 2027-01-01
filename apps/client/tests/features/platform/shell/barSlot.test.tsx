// 3069 T001 (contracts/bar-slot.md): the per-shell slot store the screens publish their bar parts to.
import React, { useState } from "react";
import { act, render, screen } from "@testing-library/react-native";
import { Text } from "react-native";
import { BarProvider, useBar, useBarPart, type BarPart, type BarSource } from "../../../../src/features/platform/shell/barSlot";

function Publisher({ source, part, onRender }: { source: BarSource; part: BarPart | null; onRender?(): void }) {
  onRender?.();
  useBarPart(source, part);
  return null;
}

function Reader() {
  const bar = useBar();
  return (
    <>
      <Text testID="title">{bar.identity?.title ?? "none"}</Text>
      <Text testID="details">{bar.details}</Text>
      <Text testID="menu">{bar.menu.map((m) => m.id).join(",")}</Text>
    </>
  );
}

/** The menu's ids, with `|` where a line stands above an item. */
function Grouped() {
  return <Text testID="grouped">{useBar().menu.map((m) => `${m.divider ? "|" : ""}${m.id}`).join(",")}</Text>;
}

const item = (id: string) => ({ id, label: id, onPress: () => {} });
const identity = (title: string) => ({ title, titleTestID: "t" });
const text = (id: string) => screen.getByTestId(id);

describe("bar slot", () => {
  it("merges the sources: screen's identity first, details screen-session-run, menu session then screen", async () => {
    await render(
      <BarProvider>
        <Publisher source="run" part={{ details: "r" }} />
        <Publisher source="session" part={{ identity: identity("session"), details: "s", menu: [item("end")] }} />
        <Publisher source="screen" part={{ identity: identity("screen"), details: "c", menu: [item("remove")] }} />
        <Reader />
      </BarProvider>,
    );
    expect(text("title")).toHaveTextContent("screen");
    expect(text("details")).toHaveTextContent("csr");
    expect(text("menu")).toHaveTextContent("end,remove");
  });

  it.each([
    ["sets the screen's menu apart from the session's before it", ["end"], "end,|remove,edit"],
    ["draws no line above a menu that stands alone", [], "remove,edit"],
  ])("%s", async (_, session, drawn) => {
    await render(
      <BarProvider>
        <Publisher source="session" part={{ menu: session.map(item) }} />
        <Publisher source="screen" part={{ menu: ["remove", "edit"].map(item) }} />
        <Grouped />
      </BarProvider>,
    );
    expect(text("grouped").props.children).toBe(drawn);
  });

  it("leaves nothing of a publisher that unmounts, and does not render the publisher again", async () => {
    let renders = 0;
    let hide = () => {};
    function Host() {
      const [shown, setShown] = useState(true);
      hide = () => setShown(false);
      return shown ? <Publisher source="session" part={{ identity: identity("gone") }} onRender={() => renders++} /> : null;
    }
    await render(
      <BarProvider>
        <Host />
        <Reader />
      </BarProvider>,
    );
    expect(text("title")).toHaveTextContent("gone");
    expect(renders).toBe(1);
    await act(async () => hide());
    expect(text("title")).toHaveTextContent("none");
  });

  it("does nothing and warns in development without a provider", async () => {
    const warn = jest.spyOn(console, "warn").mockImplementation(() => {});
    await render(<Publisher source="screen" part={{ identity: identity("x") }} />);
    expect(warn).toHaveBeenCalledWith(expect.stringContaining("useBarPart"));
    warn.mockRestore();
  });
});
