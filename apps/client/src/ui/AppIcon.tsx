// The icon renderer for Paper's `icon` props (2174 R2, FR-035): MaterialCommunityIcons from
// `@expo/vector-icons`, as Paper's default, but hidden from assistive technology. Every icon in the
// client sits in a control that carries its own accessible name; Paper's default gives the glyph
// `role="img"` with no name on the web, which axe reports.
import React from "react";
import MaterialCommunityIcons from "@expo/vector-icons/MaterialCommunityIcons";

export interface AppIconProps {
  name: string;
  color?: string;
  size: number;
  direction?: "ltr" | "rtl";
  allowFontScaling?: boolean;
  testID?: string;
}

export function AppIcon({ name, color, size, direction, allowFontScaling, testID }: AppIconProps) {
  return (
    <MaterialCommunityIcons
      name={name as React.ComponentProps<typeof MaterialCommunityIcons>["name"]}
      color={color}
      size={size}
      allowFontScaling={allowFontScaling}
      testID={testID}
      selectable={false}
      pointerEvents="none"
      aria-hidden
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      style={{ transform: [{ scaleX: direction === "rtl" ? -1 : 1 }], lineHeight: size, backgroundColor: "transparent" }}
    />
  );
}

/** Paper's settings: every `icon` prop renders through AppIcon. */
export const paperSettings = { icon: (props: AppIconProps) => <AppIcon {...props} /> };
