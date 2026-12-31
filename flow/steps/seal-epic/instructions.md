# Seal the reviewed plan

The reviewer read the plan and found no fault. Its answer ends with `Read: <digest>`: the text that it read. Seal that
text, with the digest as the reviewer named it:

    "$MICOLD_FLOW_PROGRAM" epic seal <n> --reviewed <digest>

Never read the digest yourself for this. A plan kept as a file is sealed without `--reviewed`, since its review is bound
to the commit:

    "$MICOLD_FLOW_PROGRAM" epic seal <n>

When the command refuses, because the plan changed after its review or has a fault, correct what it names, call
`micold-flow failed <this step> "<the reason>"`, then `git commit --allow-empty -m "flow: review the plan anew"` and
`micold-flow next`: the review comes again. When it did not reach GitHub, call it again.
