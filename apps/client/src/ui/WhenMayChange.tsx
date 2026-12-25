// Mounts a changing control only for a caller who may change (#1736 R5): for a viewer, or while the
// role is unknown, the control is absent from the tree (not hidden by style) and `fallback` shows.
import React, { type ReactNode } from "react";
import { useMayChange } from "../platform/api/useMayChange";

export interface WhenMayChangeProps {
  children: ReactNode;
  /** Shown instead of `children` to a caller who may not change; nothing by default. */
  fallback?: ReactNode;
}

export function WhenMayChange({ children, fallback = null }: WhenMayChangeProps) {
  return <>{useMayChange() ? children : fallback}</>;
}
