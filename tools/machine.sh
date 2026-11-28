#!/bin/sh
# Print what the machine is and how it is set, as key=value lines, for a result file.
# Reads only. It never prints a host name: results name the CPU and its settings.
# An argument, when given, is the CPU the cells are pinned to; it is printed as pinned_cpu.
set -u
val() { [ -r "$1" ] && tr '\n' ' ' < "$1" | sed 's/ *$//' || echo "unreadable"; }
echo "cpu_model=$(sed -n 's/^model name[^:]*: *//p' /proc/cpuinfo 2>/dev/null | head -1)"
echo "cpu_threads_online=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo unknown)"
echo "cpu_cores=$(awk -F: '/^physical id/ {p=$2} /^core id/ {print p "-" $2}' /proc/cpuinfo 2>/dev/null | sort -u | wc -l | tr -d ' ')"
if grep -m1 '^flags' /proc/cpuinfo 2>/dev/null | grep -qw sha_ni; then echo "sha_extensions=yes"; else echo "sha_extensions=no"; fi
echo "kernel=$(uname -sr)"
echo "libc=$(getconf GNU_LIBC_VERSION 2>/dev/null || echo unknown)"
echo "memory_kb=$(sed -n 's/^MemTotal: *\([0-9]*\).*/\1/p' /proc/meminfo 2>/dev/null)"
echo "swap_used_kb=$(awk '/^SwapTotal:/ {t=$2} /^SwapFree:/ {f=$2} END {print t - f}' /proc/meminfo 2>/dev/null)"
echo "governor=$(val /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)"
echo "turbo_off=$(val /sys/devices/system/cpu/intel_pstate/no_turbo)"
echo "smt_active=$(val /sys/devices/system/cpu/smt/active)"
echo "load_1min=$(cut -d' ' -f1 /proc/loadavg 2>/dev/null || echo unknown)"
# per CPU: busy and total clock ticks since boot; a report takes the difference over the run
echo "cpu_ticks=$(awk '/^cpu[0-9]/ {b = $2 + $3 + $4 + $7 + $8 + $9; printf "%s%s:%d:%d", (n++ ? " " : ""), substr($1, 4), b, b + $5 + $6}' /proc/stat 2>/dev/null)"
echo "pinned_cpu=${1:-}"
echo "throttle_count=$(cat /sys/devices/system/cpu/cpu*/thermal_throttle/core_throttle_count 2>/dev/null | awk '{s += $1} END {print s + 0}')"
echo "rustc=$(rustc -V 2>/dev/null || echo unknown)"
