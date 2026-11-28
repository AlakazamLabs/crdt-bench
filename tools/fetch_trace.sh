#!/bin/sh
# Download the one real editing trace by reference and check it. Nothing is added to the
# repository: the file goes to the directory given as $1 (default: a new temporary one), and
# the script prints the path to export as CRDT_BENCH_TRACE.
#
# Source: https://github.com/automerge/automerge-perf (CC BY 4.0), the keystroke history of
# Martin Kleppmann and Alastair R. Beresford's paper "A Conflict-Free Replicated JSON Datatype".
set -eu
commit=da212e984c777d31ee7d888f82637288aa4c61d3
path=edit-by-index/editing-trace.js
want=23116070719243e2950c310006dd50b3d80744be7542a86c62e7d5c2ed7326d0
dir=${1:-$(mktemp -d)}
mkdir -p "$dir"
out="$dir/automerge-paper-editing-trace.js"
curl -fsSL "https://raw.githubusercontent.com/automerge/automerge-perf/$commit/$path" -o "$out"
got=$(sha256sum "$out" | cut -d' ' -f1)
if [ "$got" != "$want" ]; then
  echo "fetch_trace: sha256 mismatch for $path at $commit: got $got, want $want" >&2
  rm -f "$out"
  exit 1
fi
echo "$out"
