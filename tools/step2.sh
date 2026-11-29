#!/bin/sh
# Step 2: the harness builds, its own tests pass (the reference text, the workloads, and the
# premise for each linked library on every workload), the report's number format passes its
# selftest, and a small matrix of cells runs.
# Run from the repository root. The last line is the overall verdict.
set -u
[ -f Cargo.toml ] && [ -f harness/Cargo.toml ] || { echo "=== step2: FAIL (run from the repository root)"; exit 3; }
rustc -vV | head -2
fail=0
cargo fetch --locked || fail=1
echo "=== fmt"
if cargo fmt -p crdt-text-bench -- --check; then echo "=== fmt: ok"; else echo "=== fmt: FAIL"; fail=1; fi
echo "=== clippy"
if cargo clippy --release --all-targets --locked -- -D warnings; then echo "=== clippy: ok"; else echo "=== clippy: FAIL"; fail=1; fi
echo "=== tests"
if cargo test --release --locked 2>&1; then echo "=== tests: ok"; else echo "=== tests: FAIL"; fail=1; fi
if python3 -I report/report_selftest.py; then :; else fail=1; fi
echo "=== cells (time and size on the system allocator, then memory on the counting one)"
dir="${CARGO_TARGET_DIR:-target}/release"
cells=0; premise=0; other=0; skipped=0; want=80
if cargo build --release --locked --bins && [ -x "$dir/bench" ] && [ -x "$dir/bench-mem" ]; then
  libs=$("$dir/bench" libraries)
  want=$(( $(echo "$libs" | wc -w) * 8 * 2 ))
  echo "library,version,workload,edits,run,metric,value"
  for lib in $libs; do
    for w in append insert-string prepend random-insert random-words random-edits random-words-multilingual random-edits-multilingual; do
      for bin in bench bench-mem; do
        cells=$((cells + 1))
        "$dir/$bin" "$lib" "$w" 6000 dry; rc=$?
        case $rc in 0) ;; 1) premise=$((premise + 1)) ;; *) other=$((other + 1)); echo "CELL-ERROR $bin $lib $w: exit $rc" ;; esac
      done
    done
  done
  # several authors: time and size only
  for lib in $libs; do
    for w in two-insert-string two-random-insert two-random-words two-random-edits offline-two-random-words; do
      cells=$((cells + 1)); want=$((want + 1))
      "$dir/bench" "$lib" "$w" 6000 dry; rc=$?
      case $rc in 0) ;; 1) premise=$((premise + 1)) ;; 3) skipped=$((skipped + 1)) ;; *) other=$((other + 1)); echo "CELL-ERROR bench $lib $w: exit $rc" ;; esac
    done
  done
  echo "=== several-author cells a row does not run: $skipped"
  # the real trace, fetched by reference into a temporary folder (removed below) and checked;
  # its cells count like the others
  tdir=$(mktemp -d)
  if trace=$(sh tools/fetch_trace.sh "$tdir"); then
    echo "=== trace: fetched and its sha256 matches"
    want=$(( want + $(echo "$libs" | wc -w) * 2 ))
    for lib in $libs; do
      for bin in bench bench-mem; do
        cells=$((cells + 1))
        CRDT_BENCH_TRACE="$trace" "$dir/$bin" "$lib" automerge-paper 0 dry; rc=$?
        case $rc in 0) ;; 1) premise=$((premise + 1)) ;; *) other=$((other + 1)); echo "CELL-ERROR $bin $lib automerge-paper: exit $rc" ;; esac
      done
    done
  else
    echo "=== trace: FAIL (not fetched, or its sha256 differs)"
    fail=1
  fi
  rm -rf "$tdir"
else
  echo "=== cells: the binaries did not build or are not in $dir"
  fail=1
fi
good=no; [ "$cells" = "$want" ] && [ "$premise" = 0 ] && [ "$other" = 0 ] && good=yes
echo "=== cells: $cells of $want run, $premise failed the premise, $other did not run: $([ $good = yes ] && echo ok || echo FAIL)"
[ $good = yes ] || fail=1
if [ "$fail" = 0 ]; then echo "=== step2: ok"; else echo "=== step2: FAIL"; fi
exit "$fail"
