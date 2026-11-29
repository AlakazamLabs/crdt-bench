#!/bin/sh
# Run the benchmark matrix and write its raw rows.
#   sh tools/run_matrix.sh OUT_DIR [RUNS] [SIZES] [CORE]
# OUT_DIR gets rows.csv (library,version,workload,edits,run,metric,value), libraries.tsv,
# notrun.tsv (library, workload, edits of each cell a row does not run), machine-start.txt
# and machine-end.txt. Before the first cell it waits for a quiet machine (tools/settle.sh)
# and writes what it saw into machine-start.txt. RUNS measured rounds (default 9) follow one warm-up round, which is
# written with run "warm" and never reported. SIZES is a quoted list of edit counts (default
# "6000 60000"). CORE pins every cell to one CPU with taskset, when given. LARGE (env), when set,
# is one more size for the two sequential workloads only (append, insert-string). ONLY (env),
# for a check of the mechanics, runs just the named single-author workloads.
#
# Each cell is one process. Within a round the libraries take turns in a rotating order, so
# no library always runs first or last. One cell per library is measured twice in every
# round (run "N" and "Na"): the report compares the two series, and a machine too noisy to
# agree with itself fails the run.
# The first round (run "warm") is also the calibration: there each timed step of a cell repeats
# until it has run for 1 s, and prints its pass count. Every later run of that cell is given
# those counts and does exactly that many passes. A step that takes over 1 s runs once.
# Run from the workspace root (the directory with Cargo.toml), after a release build.
set -u
out=${1:?usage: sh tools/run_matrix.sh OUT_DIR [RUNS] [SIZES] [CORE]}
runs=${2:-9}
sizes=${3:-"6000 60000"}
large=${LARGE:-}
core=${4:-}
dir="${CARGO_TARGET_DIR:-target}/release"
[ -x "$dir/bench" ] && [ -x "$dir/bench-mem" ] || { echo "run_matrix: build first (cargo build --release --bins)" >&2; exit 2; }
mkdir -p "$out"
pin=""
[ -n "$core" ] && command -v taskset >/dev/null 2>&1 && pin="taskset -c $core"
single=${ONLY:-"append insert-string prepend random-insert random-words random-edits random-words-multilingual random-edits-multilingual"}
# two authors: one paste each, then three shapes in which they exchange every 100 edits each
several="two-insert-string two-random-insert two-random-words two-random-edits"
[ -z "${ONLY:-}" ] || several=""
# PART (env) runs one half of the matrix, so that a long size fits two jobs: "single" is the
# single-author workloads alone, "several" the two-author ones alone. Neither runs the trace
# or the offline cell; both keep the cells that are measured twice.
part=${PART:-}
case "$part" in "") ;; single) several="" ;; several) single="" ;; *) echo "run_matrix: PART is single or several" >&2; exit 2 ;; esac
# the long-offline case (no exchange until the end), at one small size only
offline="offline-two-random-words"
offline_edits=6000
libs=$("$dir/bench" libraries)
count=$(echo "$libs" | wc -w)
# the trace goes to a temporary folder of its own, removed at the end
tdir=$(mktemp -d)
trace=$(sh tools/fetch_trace.sh "$tdir") || { rm -rf "$tdir"; echo "run_matrix: the trace was not fetched or its sha256 differs" >&2; exit 3; }
# wait for a quiet machine (tools/settle.sh), then read it: the start file holds both.
# Not quiet within SETTLE_MAX_S: stop here, before any cell (exit 4, the run is invalid).
sh tools/settle.sh > "$out/machine-start.txt"; quiet=$?
sh tools/machine.sh "$core" >> "$out/machine-start.txt"
grep '^settle_' "$out/machine-start.txt" | paste -sd' ' | sed 's/^/run_matrix: /' >&2
case "$quiet" in
  0) ;;
  4) rm -rf "$tdir"
     echo "=== run_matrix: INVALID, machine not quiet: load $(sed -n 's/^settle_load_1min=//p' "$out/machine-start.txt") after $(sed -n 's/^settle_waited_s=//p' "$out/machine-start.txt") s; no cell was run" >&2
     exit 4 ;;
  *) rm -rf "$tdir"; echo "run_matrix: tools/settle.sh failed (exit $quiet)" >&2; exit 2 ;;
esac
"$dir/bench" describe > "$out/libraries.tsv"
: > "$out/notrun.tsv"
echo "library,version,workload,edits,run,metric,value" > "$out/rows.csv"
failed=0
cell() { # binary library workload edits run
  reps=""
  [ "$1" = bench ] && [ "$5" != warm ] && reps=$(awk -F, -v l="$2" -v w="$3" -v e="$4" '
    $1 == l && $3 == w && $4 == e && $5 == "warm" {v[$6] = $7}
    END {if (v["apply_all_repeats"]) print v["apply_all_repeats"] ":" v["save_repeats"] ":" v["open_repeats"]}' "$out/rows.csv")
  CRDT_BENCH_REPEATS="$reps" CRDT_BENCH_TRACE="$trace" $pin "$dir/$1" "$2" "$3" "$4" "$5" >> "$out/rows.csv"
  rc=$?
  # 3: this row does not run this workload (said in libraries.tsv); anything else is a failure
  # notrun.tsv lists each such cell once, not once per round
  [ "$rc" = 3 ] && ! grep -qxF "$(printf '%s\t%s\t%s' "$2" "$3" "$4")" "$out/notrun.tsv" && printf '%s\t%s\t%s\n' "$2" "$3" "$4" >> "$out/notrun.tsv"
  [ "$rc" = 0 ] || [ "$rc" = 3 ] || { failed=$((failed + 1)); echo "run_matrix: FAILED $1 $2 $3 $4 run $5" >&2; }
}
round=0
for run in warm $(seq 1 "$runs"); do
  # this round's order: the library list rotated by the round number
  order=$(echo "$libs" | tr ' ' '\n' | awk -v s="$round" -v n="$count" '{a[NR - 1] = $0} END {for (i = 0; i < n; i++) print a[(i + s) % n]}')
  round=$((round + 1))
  for edits in $sizes; do
    for w in $single; do
      for lib in $order; do
        cell bench "$lib" "$w" "$edits" "$run"
        cell bench-mem "$lib" "$w" "$edits" "$run"
      done
      echo "run_matrix: at $(date +%s) round $run, $edits edits, $w done" >&2
    done
    for w in $several; do
      for lib in $order; do cell bench "$lib" "$w" "$edits" "$run"; done
      echo "run_matrix: at $(date +%s) round $run, $edits edits, $w done" >&2
    done
    # the two-author half has no single-author cell of its own, so the cell that is measured
    # twice gets its first run here (in the warm-up round too, where its pass counts are set)
    [ "$part" != several ] || for lib in $order; do cell bench "$lib" random-edits "$edits" "$run"; done
  done
  [ -n "${ONLY:-}$part" ] || for lib in $order; do
    cell bench "$lib" automerge-paper 0 "$run"
    cell bench-mem "$lib" automerge-paper 0 "$run"
    cell bench "$lib" "$offline" "$offline_edits" "$run"
  done
  if [ -n "$large" ]; then
    for w in append insert-string; do
      for lib in $order; do
        cell bench "$lib" "$w" "$large" "$run"
        cell bench-mem "$lib" "$w" "$large" "$run"
      done
      echo "run_matrix: at $(date +%s) round $run, $large edits, $w done" >&2
    done
  fi
  # the machine against itself: one cell per library again, in the same round
  [ "$run" = warm ] || for lib in $order; do
    first=$(echo "$sizes" | cut -d' ' -f1)
    cell bench "$lib" random-edits "$first" "${run}a"
  done
done
sh tools/machine.sh "$core" > "$out/machine-end.txt"
rm -rf "$tdir"
echo "=== run_matrix: $(($(wc -l < "$out/rows.csv") - 1)) rows, $failed cells failed: $([ "$failed" = 0 ] && echo ok || echo FAIL)"
[ "$failed" = 0 ]
