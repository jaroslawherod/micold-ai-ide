// The Picker step of the New session dialog (2310 FR-004): the worktrees a session can go to as a flat
// list under a search box. The dialog owns the pick and the Next button; Enter in the search box is Next.
import React, { useState } from "react";
import { ScrollView, View } from "react-native";
import { Dialog, Searchbar, Text } from "react-native-paper";
import type { Location, LocationId, Project } from "@micold/protocol";
import { Choice } from "../../components/Choice";
import type { Translator } from "../../i18n/translator";
import { locationTitle } from "../sidebar/worktreeLabel";
import type { WorktreeChoice } from "./worktreeChoices";

/** Whether a location's project, worktree or branch name contains the query, ignoring case. */
function matchesLocation(query: string, project: Project, location: Location, t: Translator["t"]): boolean {
  const q = query.trim().toLowerCase();
  return q === "" || [project.name, location.name, locationTitle(location, t), location.branch].some((name) => name.toLowerCase().includes(q));
}

export interface NewSessionPickerProps {
  /** The dialog's translator: this renders in a portal, outside the IntlProvider's context. */
  t: Translator["t"];
  choices: readonly WorktreeChoice[];
  /** The checked worktree; absent when it is gone. */
  checked: WorktreeChoice | undefined;
  /** Why nothing can be picked, translated. */
  message?: string;
  onPick(id: LocationId): void;
  /** Enter in the search box. */
  onSubmit(): void;
}

export function NewSessionPicker({ t, choices, checked, message, onPick, onSubmit }: NewSessionPickerProps) {
  const [query, setQuery] = useState("");
  const matches = choices.filter((c) => matchesLocation(query, c.project, c.location, t));
  // The checked location stays listed, first, when the search hides it: Next goes where the user sees.
  const shown = checked && !matches.includes(checked) ? [checked, ...matches] : matches;
  return (
    <Dialog.ScrollArea>
      <ScrollView style={{ maxHeight: 360 }}>
        {message ? <Text variant="bodyMedium">{message}</Text> : null}
        {choices.length > 0 ? (
          <>
            <Text variant="labelLarge">{t("session.new.location")}</Text>
            <Searchbar
              testID="new-session-location-search"
              placeholder={t("session.new.search")}
              accessibilityLabel={t("session.new.search")}
              value={query}
              onChangeText={setQuery}
              onSubmitEditing={onSubmit}
              style={{ marginVertical: 4 }}
            />
            {matches.length === 0 ? <Text variant="bodyMedium">{t("session.new.noMatch")}</Text> : null}
            <View accessibilityRole="radiogroup" testID="new-session-picker">
              {shown.map(({ location, project }) => (
                <Choice
                  key={location.id}
                  checked={location.id === checked?.location.id}
                  onPress={() => onPick(location.id)}
                  label={t("session.new.locationOption", { project: project.name, name: locationTitle(location, t) })}
                />
              ))}
            </View>
          </>
        ) : null}
      </ScrollView>
    </Dialog.ScrollArea>
  );
}
