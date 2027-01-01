// Settings › Projects from another page (#2816 FR-018), at one project's card where it is named.
import { openHref } from "../../platform/openHref";

/** Its address. */
export const PROJECT_SETTINGS_HREF = "/settings?section=projects";
export const projectSettingsHref = (project: string) => `${PROJECT_SETTINGS_HREF}&project=${encodeURIComponent(project)}`;

/** Opens it. */
export const openProjectSettings = (): void => openHref(PROJECT_SETTINGS_HREF);
