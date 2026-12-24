// Which link targets in agent text may open (#2377 FR-005, research R5). Agent text is untrusted:
// only http, https and mailto open; relative and anchor targets, every other scheme and any target
// with a control character in it (`java\tscript:`) stay inert text.
const SAFE = /^(?:https?:\/\/|mailto:)[^\s]/i;
// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f]/;

/** The trimmed `href` when its scheme is http, https or mailto (any case); else `null`. */
export function safeLinkTarget(href: string): string | null {
  const target = href.trim();
  if (CONTROL.test(target) || !SAFE.test(target)) return null;
  return target;
}
