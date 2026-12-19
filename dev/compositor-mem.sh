#!/usr/bin/env bash
# quick compositor memory, memfd, DRM fdinfo, and dmabuf check: dev/compositor-mem.sh [name, default umbriel]
set -u

COMP="${1:-umbriel}"
CPID=""
for p in /proc/[0-9]*; do
    pid=${p#/proc/}
    comm=$(cat "$p/comm" 2>/dev/null || true)
    if [ "$comm" = "$COMP" ] || [ "$comm" = "$(printf '.%s-wrapped' "$COMP" | cut -c1-15)" ]; then
        CPID="$pid"
        break
    fi
done

echo "$COMP PID: ${CPID:-none}"
[ -n "$CPID" ] || exit 1

echo "-- smaps_rollup --"
grep -E "^(Rss|Pss|Pss_Dirty|Pss_Anon|Pss_File|Pss_Shmem|Private_Dirty):" "/proc/$CPID/smaps_rollup"

echo "-- memfd mappings --"
grep -E "memfd:|wl_shm" "/proc/$CPID/smaps" 2>/dev/null || echo "  (none)"

echo "-- DRM fdinfo --"
for fd in /proc/"$CPID"/fd/*; do
    tgt=$(readlink "$fd" 2>/dev/null || continue)
    case "$tgt" in
        /dev/dri/*)
            fn=$(basename "$fd")
            awk -v tgt="$tgt" '
                /^drm-client-id:/ { cid=$2 }
                /^drm-(total|shared|resident|active|memory)-/ { gsub(/:/, "", $1); m = m " " $1 "=" $2 $3 }
                END { if (m ~ /[1-9]/) printf "%s\t%s cid=%s%s\n", cid, tgt, cid, m }
            ' "/proc/$CPID/fdinfo/$fn"
            ;;
    esac
done | sort -u -t$'\t' -k1,1 | cut -f2-

echo "-- DMABUF sizes --"
for fd in /proc/"$CPID"/fd/*; do
    tgt=$(readlink "$fd" 2>/dev/null || continue)
    case "$tgt" in
        *dmabuf*)
            fn=$(basename "$fd")
            awk '/^size:/ { sz=$2 } /^exp_name:/ { e=$2 } /^ino:/ { ino=$2 } END { printf "%s\t%s\t%s\n", sz+0, e, ino }' "/proc/$CPID/fdinfo/$fn"
            ;;
    esac
done | awk -F'\t' '
{
    sz=$1+0; e=$2; ino=$3
    if (!(ino in seen)) { seen[ino]=1; cnt++; tot+=sz; by[sz " (" e ")"]++ }
}
END {
    printf "  Unique dmabufs: %d (%.1f MiB)\n", cnt, tot/1048576.0
    for (k in by) { split(k, a, " "); printf "    %3d x %6.2f MiB %s\n", by[k], a[1]/1048576.0, k }
}
' | sort -k3 -rn

echo "-- meminfo Shmem/Unevictable/SUnreclaim --"
grep -E "^(MemAvailable|Shmem|Unevictable|SUnreclaim):" /proc/meminfo
