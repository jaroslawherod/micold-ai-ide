// A link in a popover's panel: following it closes the panel, which would otherwise stay over where it leads.
import React from "react";
import { usePopoverClose } from "./AppPopover";
import { TextLink, type TextLinkProps } from "./TextLink";

export function PopoverLink({ onPress, ...props }: TextLinkProps) {
  const close = usePopoverClose();
  return (
    <TextLink
      row
      {...props}
      onPress={() => {
        close();
        onPress();
      }}
    />
  );
}
