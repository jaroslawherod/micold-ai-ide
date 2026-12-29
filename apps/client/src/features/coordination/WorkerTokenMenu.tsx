// A worker row's menu (#3141): the token use of its task, else of its session.
import type { ChildRow } from "@micold/protocol";
import React from "react";
import { useT } from "../../i18n/IntlProvider";
import { OverflowMenu } from "../../ui/OverflowMenu";
import { useOpenTokenUse } from "../sessions/tokenUse/open";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

export interface WorkerTokenMenuProps {
  worker: ChildRow;
  /** The row's name, which the menu's button names. */
  title: string;
  /** `<prefix>-menu-<unit>` is the button, `<prefix>-tokens-<unit>` the item. */
  prefix: string;
}

export function WorkerTokenMenu({ worker: c, title, prefix }: WorkerTokenMenuProps) {
  const t = useT();
  const task = useSnapshot((s) => s.snapshot?.tasks)?.find((x) => x.unit === c.unit);
  const openTokenUse = useOpenTokenUse();
  const use = task ? ({ kind: "task", id: task.id } as const) : c.session ? ({ kind: "session", id: c.session } as const) : undefined;
  if (!use) return null;
  return (
    <OverflowMenu
      label={t("board.actions", { title })}
      items={[{ id: `${prefix}-tokens-${c.unit}`, label: t("tokenUse.menu"), onPress: () => openTokenUse(use) }]}
      compact
      plain
      testID={`${prefix}-menu-${c.unit}`}
    />
  );
}
