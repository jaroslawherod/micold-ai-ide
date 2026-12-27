// A link into the published user guide (#1952 FR-007, FR-008): opened in a new tab with no opener and
// no referrer (`openExternalLink`).
import React from "react";
import { openExternalLink } from "../platform/openLink";
import { TextLink, type TextLinkProps } from "./TextLink";

export interface DocsLinkProps extends Omit<TextLinkProps, "href" | "onPress"> {
  /** The page to open. */
  url: string;
}

export function DocsLink({ url, label, testID }: DocsLinkProps) {
  return <TextLink label={label} href={url} testID={testID} onPress={() => openExternalLink(url)} />;
}
