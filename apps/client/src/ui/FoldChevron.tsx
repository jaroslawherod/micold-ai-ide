// The mark of a fold (#2381 M5.3): down when open, towards the text when folded, mirrored right to left.
import React from "react";
import { useIsRtl } from "../platform/direction";
import { AppIcon } from "./AppIcon";

const SIZE = 16;

export function FoldChevron({ open, color }: { open: boolean; color: string }) {
  const rtl = useIsRtl();
  return <AppIcon name={open ? "chevron-down" : rtl ? "chevron-left" : "chevron-right"} size={SIZE} color={color} />;
}
