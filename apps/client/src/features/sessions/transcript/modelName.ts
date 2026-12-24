/** The display name of a resolved Claude model id: family and version ("claude-sonnet-5-5" is "Sonnet 5.5").
 * The version is parsed from the reported id, with no table of known models, so a new version or family shows
 * correctly with no code change; an id of an unknown shape is returned as given, never cut to a bare family. */
export function formatModelId(id: string): string {
  const parts = id
    .trim()
    .toLowerCase()
    .replace(/\[[^\]]*\]$/, "") // context-window suffix such as "[1m]"
    .split("-");
  if (parts[0] !== "claude") return id;
  const rest = parts.slice(1).filter((p) => !/^\d{8}$/.test(p)); // a build date is not a version
  const at = rest.findIndex((p) => /^[a-z]+$/.test(p));
  if (at < 0) return id;
  // New ids put the version after the family ("sonnet-5-5"), old ones before it ("3-5-sonnet").
  const after = rest.slice(at + 1);
  const before = rest.slice(0, at);
  const version = (after.length > 0 ? after : before).join(".");
  if (!/^\d+(\.\d+)*$/.test(version)) return id;
  const family = rest[at]!;
  const name = family.charAt(0).toUpperCase() + family.slice(1);
  return `${name} ${version}`;
}
