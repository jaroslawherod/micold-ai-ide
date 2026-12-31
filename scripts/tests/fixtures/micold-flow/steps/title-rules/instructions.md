# The title of this repository's pull requests

The release notes are made from the titles, and CI asks for a change of the user guide by the prefix `feat`.

- A conventional commit prefix: `feat(NNN):` for behaviour of a specification, `fix(<area>):` for a fault, `docs(NNN):`
  for specification documents, else `ci`, `build`, `test`, `chore`, `refactor` or `docs` with the area.
- The title ends with `(#<issue>)`.
- The body names the issue with `Refs #<issue>`, not `Closes`: a task of several pull requests stays open after the first.
