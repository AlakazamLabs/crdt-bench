"""Read `cargo metadata` JSON on stdin; print each package's licence and a verdict.

The policy is deny.toml beside this workspace's manifest (the first argument). A licence
expression passes when it can be satisfied with allowed licences only: `A OR B` passes if
either side does, `A AND B` only if both do. A package with no licence field, or with only a
licence file, is refused (read it by hand).

An exception names ONE crate and the exact licence string it may carry (a licence a crate
declares in the old `+` form, such as `MPL-2.0+`, is named without the `+`, the only form
cargo-deny accepts). It is counted and printed. An exception that no package uses is itself a failure, so the list cannot go stale,
and any package outside the allow list with no exception of its own is refused.
"""
import json
import re
import sys
import tomllib

ALLOWED = set()


def passes(expr):
    expr = expr.replace("/", " OR ")
    tokens = re.findall(r"\(|\)|[A-Za-z0-9.+-]+", expr)
    pos = 0

    def atom():
        nonlocal pos
        tok = tokens[pos]
        pos += 1
        if tok == "(":
            value = either()
            pos += 1
            return value
        if pos < len(tokens) and tokens[pos] == "WITH":
            pos += 2
            return False
        return tok in ALLOWED

    def both():
        nonlocal pos
        value = atom()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            value = atom() and value
        return value

    def either():
        nonlocal pos
        value = both()
        while pos < len(tokens) and tokens[pos] == "OR":
            pos += 1
            value = both() or value
        return value

    try:
        value = either()
    except IndexError:
        return False
    return value and pos == len(tokens)


def main():
    with open(sys.argv[1], "rb") as f:
        policy = tomllib.load(f)["licenses"]
    ALLOWED.update(policy["allow"])
    exceptions = {e["crate"]: set(e["allow"]) for e in policy.get("exceptions", [])}
    meta = json.load(sys.stdin)
    own = set(meta["workspace_members"])
    refused = 0
    used = set()
    rows = sorted((p["name"], p["version"], p.get("license"), p["id"]) for p in meta["packages"])
    for name, version, licence, pid in rows:
        if pid in own:
            continue
        if licence and passes(licence):
            word = "ok       "
        elif licence and (licence in exceptions.get(name, ()) or (licence.endswith("+") and licence[:-1] in exceptions.get(name, ()))):
            word = "EXCEPTION"
            used.add(name)
        else:
            word = "REFUSED  "
            refused += 1
        print(f"{word} {name} {version}: {licence or '(no licence field)'}")
    stale = sorted(set(exceptions) - used)
    for name in stale:
        print(f"STALE     exception for {name}: no package uses it")
    total = len(rows) - len(own)
    bad = refused + len(stale)
    print(f"=== licences: {total} packages, {len(used)} by named exception, {refused} refused, {len(stale)} stale exceptions: {'ok' if bad == 0 else 'FAIL'}")
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
