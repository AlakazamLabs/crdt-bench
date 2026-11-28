#!/bin/sh
# floor_check.sh ROWS: one line per cell and timed step of a rows file, and a non-zero exit if
# any measured run of a step used another pass count than its cell's calibrated one. No pipe
# stands between the verdict and the exit code.
set -u
rows=${1:?usage: sh tools/floor_check.sh ROWS_CSV}
tmp=$(mktemp)
# Per cell and step: the calibrated count, whether every measured run used it, and the time
# the step's passes took together in the shortest measured run (printed, not judged: a fixed
# count makes every round do the same work, it does not promise a full second)
awk -F, '
  NR == 1 {next}
  {k = $1 "," $3; split("apply_all save open", steps, " ")}
  $6 ~ /_repeats$/ {step = $6; sub(/_repeats$/, "", step); if ($5 == "warm") cal[k, step] = $7; else {n[k, step]++; if ($7 != cal[k, step]) bad[k, step]++; cnt[k, step, $5] = $7}; keys[k] = 1}
  $6 == "apply_all_ns" || $6 == "save_ns" || $6 == "open_read_edit_ns" {step = $6; sub(/_ns$/, "", step); sub(/_read_edit$/, "", step); if ($5 != "warm") ns[k, step, $5] = $7}
  END {
    for (k in keys) for (i = 1; i <= 3; i++) {
      s = steps[i]; low = -1
      for (c in cnt) {split(c, p, SUBSEP); if (p[1] == k && p[2] == s) {t = ns[k, s, p[3]] * cnt[c] / 1e9; if (low < 0 || t < low) low = t}}
      ok = (bad[k, s] + 0 == 0 && n[k, s] > 0)
      if (!ok) wrong++
      printf "== FLOOR %s %s: calibrated %d passes, %d measured runs, %d with another count, shortest total %.2f s: %s\n", k, s, cal[k, s], n[k, s], bad[k, s] + 0, low, ok ? "ok" : "FAIL"
    }
    print "=== floor: " (wrong + 0) " steps wrong"
    exit wrong > 0
  }' "$rows" > "$tmp"; rc=$?
sort "$tmp"
rm -f "$tmp"
exit $rc
