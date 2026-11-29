#!/bin/sh
# Wait for a quiet machine before timing starts, then print what was seen, as key=value lines
# for machine-start.txt. Reads only /proc. Quiet means either:
#   - the 1-minute load average is below LOAD_MAX (0.5), or
#   - over the last 60 s, all CPUs together were busy for at most 2% of their clock ticks
#     (a 1-minute load average falls slowly after a build, while the ticks show the machine
#     idle at once).
# Every reading (every 5 s) is printed to stderr as it waits, so a wait is never silent.
# It waits at most SETTLE_MAX_S seconds (env, default 600; 0 checks once and does not wait).
# Then it prints settle_by=timeout, says "machine not quiet: load X after Y s" on stderr and
# exits 4: tools/run_matrix.sh then stops before the first cell and the run is invalid.
# report/report.py judges the printed figures itself, with the same two limits.
set -u
LOAD_MAX=0.5
WINDOW=60
GIVE_UP=${SETTLE_MAX_S:-600}
STEP=5
case "$GIVE_UP" in '' | *[!0-9]*) echo "settle: SETTLE_MAX_S is a whole number of seconds, not '$GIVE_UP'" >&2; exit 2 ;; esac
load() { cut -d' ' -f1 /proc/loadavg 2>/dev/null || echo unknown; }
# busy and total ticks of all CPUs together (the same fields as machine.sh's cpu_ticks)
ticks() { awk '/^cpu / {b = $2 + $3 + $4 + $7 + $8 + $9; print b, b + $5 + $6}' /proc/stat 2>/dev/null; }
below() { awk -v l="$1" -v m="$LOAD_MAX" 'BEGIN {exit !(l + 0 == l && l < m)}'; }
echo "settle: waiting up to $GIVE_UP s for a quiet machine (1-minute load below $LOAD_MAX, or all CPUs busy for at most 2% of $WINDOW s)" >&2
waited=0
by=timeout
idle=none
w0=$(ticks)
t0=0
while :; do
  now=$(load)
  if [ $((waited - t0)) -ge "$WINDOW" ]; then
    w1=$(ticks)
    idle=$(echo "$w0 $w1" | awk '{t = $4 - $2; if (t > 0) printf "%.2f", 100 * ($3 - $1) / t; else print "none"}')
    w0=$w1
    t0=$waited
  fi
  if [ "$idle" = none ]; then busy="not read yet (first after $WINDOW s)"; else busy="${idle}% of the last $WINDOW s"; fi
  echo "settle: after $waited s: 1-minute load $now, all CPUs busy $busy" >&2
  if below "$now"; then by=load; break; fi
  if [ "$t0" = "$waited" ] && [ "$idle" != none ] && awk -v p="$idle" 'BEGIN {exit !(p <= 2)}'; then by=idle-ticks; break; fi
  [ "$waited" -ge "$GIVE_UP" ] && break
  sleep "$STEP"
  waited=$((waited + STEP))
done
echo "settle_load_max=$LOAD_MAX"
echo "settle_max_s=$GIVE_UP"
echo "settle_waited_s=$waited"
echo "settle_load_1min=$now"
echo "settle_idle_window_s=$WINDOW"
echo "settle_idle_busy_pct=$idle"
echo "settle_by=$by"
if [ "$by" = timeout ]; then
  echo "settle: machine not quiet: load $now after $waited s (all CPUs busy $busy); the run is invalid" >&2
  exit 4
fi
echo "settle: quiet ($by) after $waited s" >&2
