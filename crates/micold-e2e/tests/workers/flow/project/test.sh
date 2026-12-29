# The words of a file with two lines.
printf 'one two\nthree\n' >"${TMPDIR:-/tmp}/words"
[ "$(python3 wordcount.py "${TMPDIR:-/tmp}/words")" = 3 ] && echo "checked by the default branch"
