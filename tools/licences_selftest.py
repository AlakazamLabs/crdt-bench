"""The licence check must fail when it should. Four planted cases against the real deny.toml:
the real exception set passes; another crate under an excepted licence is refused; an
exception nothing uses is stale; a named crate under a different licence is refused.
Run from the workspace root. Prints one verdict line; exit 1 if any case reads wrong.
"""
import json
import subprocess
import sys
import tomllib

with open("deny.toml", "rb") as f:
    EXC = [(e["crate"], e["allow"][0]) for e in tomllib.load(f)["licenses"]["exceptions"]]


def run(packages):
    meta = {
        "workspace_members": ["self"],
        "packages": [{"name": "self", "version": "0", "license": None, "id": "self"}]
        + [{"name": n, "version": "1", "license": l, "id": n} for n, l in packages],
    }
    done = subprocess.run([sys.executable, "-I", "tools/licences.py", "deny.toml"], input=json.dumps(meta), text=True, capture_output=True)
    return done.returncode


base = EXC + [("some-permissive-crate", "MIT OR Apache-2.0")]
cases = [
    ("the real exception set passes", base, 0),
    ("another crate under an excepted licence is refused", base + [("another-crate", EXC[0][1])], 1),
    ("an unused exception is stale", base[1:], 1),
    ("a named crate under a different licence is refused", [(EXC[0][0], "GPL-3.0-only")] + base[1:], 1),
]
wrong = 0
for what, packages, want in cases:
    got = run(packages)
    wrong += got != want
    print(f"{'ok   ' if got == want else 'WRONG'} {what}: exit {got}, expected {want}")
print(f"=== licence check self-test: {len(cases)} cases, {wrong} wrong: {'ok' if wrong == 0 else 'FAIL'}")
sys.exit(1 if wrong else 0)
