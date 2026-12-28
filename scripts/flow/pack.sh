#!/usr/bin/env bash
# Pack the flow framework as one file, for a project's developers and its CI
# (specs/3060-project-flows/contracts/commands.md):
#
#   scripts/flow/pack.sh <dir>
#
# Writes <dir>/micold-flow.pyz: the program with the default steps, the presets and the licence. The same source gives
# the same bytes: the names are sorted, the times fixed, and nothing is compressed, which would depend on the zlib that
# is there.
set -euo pipefail

[ $# -eq 1 ] || { echo "usage: pack.sh <dir>" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
mkdir -p "$1"

python3 -I - "$root" "$1/micold-flow.pyz" <<'PY'
import sys
import zipfile
from pathlib import Path

root, target = Path(sys.argv[1]), Path(sys.argv[2])
flow = root / "flow"
files = {
    # Python starts this one. It must stay readable for an older Python, which micold_flow/__main__.py then refuses.
    "__main__.py": b"import micold_flow.__main__  # noqa: F401\n",
    "LICENSE": (root / "LICENSE").read_bytes(),
}
for part in [".claude-plugin", "micold_flow", "presets", "steps"]:
    for path in (flow / part).rglob("*"):
        if path.is_file() and "__pycache__" not in path.parts:
            files[path.relative_to(flow).as_posix()] = path.read_bytes()

with open(target, "wb") as file:
    file.write(b"#!/usr/bin/env python3\n")
    with zipfile.ZipFile(file, "w", zipfile.ZIP_STORED) as archive:
        for name in sorted(files):
            entry = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            entry.create_system, entry.external_attr = 3, 0o100644 << 16
            archive.writestr(entry, files[name])
PY
echo "packed $1/micold-flow.pyz"
