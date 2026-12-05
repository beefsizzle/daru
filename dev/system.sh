#!/bin/sh
# how busy the whole system is while idle, over a window: dev/system.sh [seconds, default 60] [rows, default 25]
# context switches and interrupts come from /proc/stat, CPU from its cpu line (all cores, idle and iowait count as
# idle). a process's wakeups are the voluntary context switches of all its threads, so the shell's row compares
# directly with everything else. leave the desktop alone while it runs; the terminal or app it runs from shows up too
set -eu

seconds="${1:-60}"
rows="${2:-25}"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# pid, wakeups so far, name (spaces made _ so the name stays one field); a process that exits halfway is skipped
processes() {
    for proc in /proc/[0-9]*; do
        name=$(tr ' ' '_' <"$proc/comm" 2>/dev/null) || continue
        woke=$(cat "$proc"/task/*/status 2>/dev/null | awk '/^voluntary_ctxt_switches/ { s += $2 } END { print s + 0 }')
        echo "${proc#/proc/} $woke $name"
    done | sort -k1,1
}

# context switches, interrupts, all CPU ticks, idle ticks
totals() {
    awk '/^ctxt/ { c = $2 } /^intr/ { i = $2 } /^cpu / { for (k = 2; k <= NF; k++) t += $k; idle = $5 + $6 } END { print c, i, t, idle }' /proc/stat
}

before=$(totals)
processes >"$work/before"

echo "counting for $seconds s, leave the desktop alone..."
sleep "$seconds"

after=$(totals)
processes >"$work/after"

echo "$before $after" | awk -v s="$seconds" '{
    printf "system: %.0f context switches/s, %.0f interrupts/s, CPU busy %.2f%% (all cores)\n",
        ($5 - $1) / s, ($6 - $2) / s, 100 * (1 - ($8 - $4) / ($7 - $3))
}'

if [ -r /proc/meminfo ]; then
    awk '/^MemTotal:/ { t = $2 } /^MemAvailable:/ { a = $2 } END { printf "memory: %.1f of %.1f GiB in use\n", (t - a) / 1048576, t / 1048576 }' /proc/meminfo
fi

echo "wakeups/s by process:"
join "$work/before" "$work/after" | awk -v s="$seconds" '{
    woke = $4 - $2
    if (woke > 0) { printf "%7.1f  %s (%s)\n", woke / s, $3, $1; total += woke }
} END { printf "%7.1f  all processes\n", total / s }' | sort -rn | head -n "$((rows + 1))"
