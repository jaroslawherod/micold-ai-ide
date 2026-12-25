#!/usr/bin/env bash
# The UI design rules doc (#2381, M2): exists, covers every FR-001 topic, is linked from CLAUDE.md and
# the client docs, and states the same radii, spacing and type values as the Rust token source.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

doc=docs/development/ui-design-rules.md
fail=0
bad() { echo "FAIL: $*"; fail=1; }

[ -f "$doc" ] || { echo "FAIL: $doc is missing"; exit 1; }

for topic in "Principles" "Spacing scale" "Type scale and roles" "Radius and elevation" "Colour roles" \
  "Density" "Iconography" "Motion" "Light and dark" "Empty, loading and error states" \
  "Buttons" "Inputs" "Dialogs" "Lists" "Cards" "Menus" "Chips" "Banners" "Toolbars" "Composer" \
  "Transcript cards" "Font"; do
  grep -q "^#\+ $topic" "$doc" || bad "$doc has no section '$topic'"
done

for f in CLAUDE.md docs/development/client.md docs/development/client-theme.md; do
  grep -q "ui-design-rules" "$f" || bad "$f does not link ui-design-rules"
done
grep -q "development/ui-design-rules.md" docs/SUMMARY.md || bad "docs/SUMMARY.md has no entry for the rules doc"

# Values: the doc table rows must match the token source.
tok=crates/micold-core/src/platform/tokens
row() { grep -E "^\| \`$1\` \|" "$doc" | head -1; }
# spacing: `spacing.xs` | 5 ...
for pair in "xs:XS" "sm:SM" "md:MD" "lg:LG" "xl:XL"; do
  name=${pair%%:*}; const=${pair##*:}
  want=$(grep -E "pub const $const: f32" "$tok/mod.rs" | sed -E 's/.*= ([0-9.]+);.*/\1/; s/\.0$//')
  got=$(row "spacing.$name" | awk -F'|' '{gsub(/ /,"",$3); print $3}')
  [ "$want" = "$got" ] || bad "spacing.$name: doc says '$got', tokens say '$want'"
done
for pair in "none:NONE" "small:SMALL" "medium:MEDIUM" "large:LARGE"; do
  name=${pair%%:*}; const=${pair##*:}
  want=$(grep -E "pub const $const: f32" "$tok/shape.rs" | sed -E 's/.*= ([0-9.]+);.*/\1/; s/\.0$//')
  got=$(row "shape.$name" | awk -F'|' '{gsub(/ /,"",$3); print $3}')
  [ "$want" = "$got" ] || bad "shape.$name: doc says '$got', tokens say '$want'"
done
# type: `bodyMedium` | 14 / 21 | 400
for pair in titleLarge:TITLE_LARGE titleMedium:TITLE_MEDIUM titleSmall:TITLE_SMALL bodyLarge:BODY_LARGE \
  bodyMedium:BODY_MEDIUM bodySmall:BODY_SMALL labelLarge:LABEL_LARGE labelMedium:LABEL_MEDIUM labelSmall:LABEL_SMALL; do
  name=${pair%%:*}; const=${pair##*:}
  want=$(grep -E "^pub const $const: TypeRole" "$tok/typography.rs" |
    sed -E 's/.*role\("[a-z_]+", ([0-9.]+), ([0-9.]+), ([0-9]+),.*/\1 \/ \2|\3/; s/\.0//g')
  r=$(row "$name")
  got=$(echo "$r" | awk -F'|' '{gsub(/^ +| +$/,"",$3); gsub(/^ +| +$/,"",$4); print $3 "|" $4}')
  [ "$want" = "$got" ] || bad "$name: doc says '$got', tokens say '$want'"
done

[ "$fail" = 0 ] && echo "ui-rules-doc: ok"
exit "$fail"
