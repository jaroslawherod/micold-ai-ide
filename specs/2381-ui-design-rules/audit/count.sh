#!/usr/bin/env bash
# M0 audit counts (#2381): reproducible grep counts over apps/client/src, production code only (no tests).
# Usage, from the repo root: bash specs/2381-ui-design-rules/audit/count.sh
set -u
cd "$(git rev-parse --show-toplevel)/apps/client/src"
files() { find . -name '*.ts' -o -name '*.tsx' | grep -v -e '\.test\.' -e '/__tests__/' -e 'tokens.generated' | sort; }
n() { files | xargs grep -E "$1" 2>/dev/null | wc -l; }
nf() { files | xargs grep -lE "$1" 2>/dev/null | wc -l; }

echo "files scanned: $(files | wc -l)"
echo
echo "## Radius"
echo "borderRadius literal numbers:  $(n 'borderRadius: *[0-9]')"
echo "  by value:"
files | xargs grep -ohE 'borderRadius: *[0-9]+' | sed 's/borderRadius: *//' | sort -n | uniq -c | sed 's/^/    /'
echo "borderRadius from shape.*:     $(n 'borderRadius: *(shape|theme\.shape)')"
echo "corner radius shorthands (borderTopLeftRadius etc.) literal: $(n 'border(Top|Bottom)(Left|Right)Radius: *[0-9]')"
echo
echo "## Spacing"
echo "spacing.* uses:                $(files | xargs grep -ohE 'spacing\.[a-zA-Z0-9]+' | wc -l)"
echo "  by step:"
files | xargs grep -ohE 'spacing\.[a-zA-Z0-9]+' | sort | uniq -c | sort -rn | sed 's/^/    /'
echo "raw padding/margin/gap literals (non-zero): $(n '(padding|margin|gap|rowGap|columnGap)(Horizontal|Vertical|Top|Bottom|Left|Right|Start|End)?: *-?[1-9][0-9]*')"
echo "  by value:"
files | xargs grep -ohE '(padding|margin|gap|rowGap|columnGap)(Horizontal|Vertical|Top|Bottom|Left|Right|Start|End)?: *-?[1-9][0-9]*' | sed -E 's/.*: *//' | sort -n | uniq -c | sort -rn | sed 's/^/    /'
echo
echo "## Raw colors and font sizes"
echo "hex color literals (#rgb/#rrggbb[aa]): $(n "['\"]#[0-9a-fA-F]{3,8}['\"]")"
echo "rgb()/rgba() literals:                 $(n 'rgba?\(')"
echo "fontSize literals:                     $(n 'fontSize: *[0-9]')"
echo "fontWeight literals:                   $(n 'fontWeight: *')"
echo "fontFamily literals:                   $(n 'fontFamily: *')"
echo "elevation/shadow literals:             $(n '(elevation|shadowRadius|boxShadow): *[0-9\"'"'"']')"
echo
echo "## Typography roles (variant=\"...\")"
files | xargs grep -ohE 'variant="[a-zA-Z]+"' | sort | uniq -c | sort -rn | sed 's/^/    /'
echo "<Text uses with variant:   $(n '<Text[^>]*variant=')"
echo "<Text uses, all:           $(n '<Text[ >]')"
echo
echo "## Components"
for c in Button TextInput Dialog IconButton Chip Menu Card Divider List.Item Snackbar Banner Switch RadioButton Checkbox Surface Portal SegmentedButtons Tooltip ActivityIndicator; do
  printf '%-18s %s\n' "<$c" "$(n "<$c([^A-Za-z]|$)")"
done
echo
echo "Button modes:"
files | xargs perl -0777 -ne 'while(/<Button\b([^>]*?)>/gs){ $a=$1; print(($a=~/mode="([a-z-]+)"/ ? $1 : "(none)"),"\n") }' | sort | uniq -c | sort -rn | sed 's/^/    /'
echo "custom components in src/components: $(ls components/*.tsx | wc -l)"
echo "feature components importing react-native-paper directly: $(nf "from \"react-native-paper\"")"
echo "files importing react-native-paper: $(nf 'react-native-paper')"
echo
echo "## Icons"
echo "icon=\"...\" / name=\"...\" string literal uses: $(n '(icon|name)="[a-z-]+"')"
echo "distinct icon sizes (size={N}):"
files | xargs grep -ohE 'size=\{[0-9]+\}' | sort | uniq -c | sort -rn | sed 's/^/    /'
echo
echo "## Opacity"
echo "opacity literals: $(n 'opacity: *[0-9.]')"
files | xargs grep -ohE 'opacity: *[0-9.]+' | sed 's/opacity: *//' | sort | uniq -c | sort -rn | sed 's/^/    /'
