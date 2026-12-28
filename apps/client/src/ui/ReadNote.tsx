// What stands where a read's data will be (#3109 FR-007, FR-008): the indicator before the first answer, the
// reason when it failed, nothing once there is a value. A value that could not be read again stays, under the
// reason. It has no retry: its place asks again when it is shown again.
import React from "react";
import { useT } from "../i18n/IntlProvider";
import type { Read } from "../platform/api/useRead";
import { AppBanner } from "./AppBanner";
import { AppLoading } from "./AppLoading";

export interface ReadNoteProps {
  read: Pick<Read<unknown>, "value" | "failure" | "loading">;
  /** What is read, as the person knows it: the title of its part. */
  name: string;
  /** The indicator is `<testID>-loading`, the reason `<testID>-failed`. */
  testID: string;
}

export function ReadNote({ read: { value, failure, loading }, name, testID }: ReadNoteProps) {
  const t = useT();
  if (value === undefined && (loading || !failure)) return <AppLoading testID={`${testID}-loading`} label={t("settings.loading", { name })} />;
  return failure ? <AppBanner tone="error" testID={`${testID}-failed`} text={t("settings.partFailed", { name, reason: t(failure) })} /> : null;
}
