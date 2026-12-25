// One line of kit text that is cut when it does not fit, with the full text in a tooltip (#2989). A screen
// reader reads the full text from the line itself, so the line is no stop of the Tab order.
import React from "react";
import { Pressable } from "react-native";
import { AppText, type TextRole, type TextTone } from "./AppText";
import { Tooltip } from "./Tooltip";

export interface CutTextProps {
  children: string;
  role?: TextRole;
  tone?: TextTone;
  testID?: string;
}

export function CutText({ children, ...text }: CutTextProps) {
  return (
    <Tooltip title={children}>
      <Pressable accessible={false} focusable={false}>
        <AppText numberOfLines={1} {...text}>
          {children}
        </AppText>
      </Pressable>
    </Tooltip>
  );
}
