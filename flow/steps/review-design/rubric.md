# Review the plan of the feature

You did not write it, and you change no file. Read the specification, the constitution of the project, then the plan, the
research, the data model and the contracts.

- The check against the constitution covers every principle of it. Each justified violation is named with its reason.
- Every functional requirement maps to a part of the plan, a contract or an entity of the data model.
- The plan names modules and types of this repository that exist, or marks them as new: confirm the paths and names in the
  code.
- The plan keeps the rules of the constitution for how the product runs and where its state lives.
- The test strategy says which layer tests each requirement.
- The research records each decision with its rejected alternatives.

Report each finding with file and line, what is wrong, what you saw that shows it and what would settle it. A BLOCKER or a
MAJOR makes the verdict `changes`. Give the verdict first, in the form you were asked for; without one, `clean` or
`changes`.
