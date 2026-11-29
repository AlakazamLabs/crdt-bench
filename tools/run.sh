#!/bin/sh
# The full run on a reserved, quiet machine: build, one warm-up round and nine measured rounds
# at both sizes, the report and its checks. Run from the repository root:
#   sh tools/run.sh [--warm] [LARGE]
# LARGE, when given, adds that size for the two sequential workloads. SIZES (env) replaces the
# two sizes, for a machine whose jobs are limited in time. Every cell is pinned to
# one CPU: the last one this process may use.
set -u
warm=0
if [ "${1:-}" = --warm ]; then warm=1; shift; fi
# Build from nothing, inside this run's own directory: no shared target directory, no compiler
# wrapper, no build cache. Printed, and the run refuses otherwise. The run cannot see every
# build cache: if your machine or CI runner restores one, say so by setting BENCH_HAS_BUILD_CACHE
# to anything non-empty, and the run refuses.
# --warm skips this check and keeps target-job/ from an earlier run (a quick try, not a result
# to publish); without it, target-job/ is deleted first, so the build starts from nothing.
export CARGO_TARGET_DIR="$PWD/target-job" RUSTC_WRAPPER= SCCACHE_DISABLE=1
echo "== COLD-BUILD CHECK: CARGO_TARGET_DIR=$CARGO_TARGET_DIR | RUSTC_WRAPPER='$RUSTC_WRAPPER' | SCCACHE_DISABLE=$SCCACHE_DISABLE | BENCH_HAS_BUILD_CACHE='${BENCH_HAS_BUILD_CACHE:-}' | run dir $PWD | --warm=$warm"
case "$CARGO_TARGET_DIR" in "$PWD"/*) g=0 ;; *) g=1 ;; esac
if [ "$warm" = 1 ]; then
  echo "== COLD-BUILD CHECK skipped (--warm): not a result to publish"
else
  [ -z "$RUSTC_WRAPPER" ] && [ "$SCCACHE_DISABLE" = 1 ] && [ -z "${BENCH_HAS_BUILD_CACHE:-}" ] && [ "$g" = 0 ] || { echo "== CELL cold-build-check exit=1"; exit 5; }
fi
[ -f Cargo.toml ] && [ -f harness/Cargo.toml ] || { echo "=== run: FAIL (run from the repository root)"; exit 3; }
[ "$warm" = 1 ] || rm -rf "$CARGO_TARGET_DIR"
cargo fetch --locked || exit 1
cargo build --release --locked --bins || { echo "=== run: FAIL (build)"; exit 1; }
core=$(python3 -I -c "
import re
for line in open('/proc/self/status'):
    if line.startswith('Cpus_allowed_list'):
        print(re.split('[,-]', line.split()[1])[-1])
")
echo "=== run: cells pinned to CPU ${core:-none}"
out=out/run
mkdir -p "$out"
t0=$(date +%s)
LARGE=${1:-} sh tools/run_matrix.sh "$out" 9 "${SIZES:-6000 60000}" "$core"; a=$?
echo "=== matrix wall: $(( $(date +%s) - t0 )) s"
# the CPU settings a valid run needs, checked at the start and at the end (README, "The machine")
python3 -I report/report.py "$out" --expect governor=performance turbo_off=1 smt_active=0; b=$?
echo "--- machine at the start"; grep -v '^$' "$out/machine-start.txt"
echo "--- machine at the end"; grep -v '^$' "$out/machine-end.txt"
echo "=== run: matrix exit $a, report exit $b"
[ "$a" = 0 ] && [ "$b" = 0 ]
