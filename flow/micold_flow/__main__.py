"""`python3 -m micold_flow`, and the single file. An older Python must be able to read this file, to say what it lacks."""

import sys

if sys.version_info < (3, 11):
    sys.stderr.write("micold-flow needs Python 3.11 or later, this is %d.%d\n" % sys.version_info[:2])
    sys.exit(2)

from micold_flow.cli import main  # noqa: E402

sys.exit(main(sys.argv[1:]))
