#!/usr/bin/env bash
# full idle memory, wakeup, and DRM/dmabuf audit: dev/footprint.sh [compositor, default umbriel] [seconds, default 3]
# breaks down /proc/meminfo, tmpfs/zram, top processes by PSS (VmRSS* for unreadable/root procs),
# service groups, detailed compositor smaps/libs/dmabufs/thread wakeups, and DRM fdinfo across clients.
# optional: EXCLUDE_REGEX='pattern' dev/footprint.sh  to separate an active editor/browser from the idle subtotal.
set -u

COMP="${1:-umbriel}"
SECS="${2:-3}"
EXCL="${EXCLUDE_REGEX:-}"

echo "=== 0. SYSTEM / KERNEL / UPTIME / TMPFS / ZRAM ==="
echo "Kernel: $(cat /proc/version 2>/dev/null)"
echo "Uptime: $(uptime -p 2>/dev/null || cat /proc/uptime)"
df -h -t tmpfs -t devtmpfs 2>/dev/null || true
zramctl 2>/dev/null || cat /proc/swaps 2>/dev/null || true

echo ""
echo "=== 1. /proc/meminfo ==="
awk '
BEGIN {
    keys["MemTotal:"]=1; keys["MemFree:"]=1; keys["MemAvailable:"]=1;
    keys["Buffers:"]=1; keys["Cached:"]=1; keys["SwapCached:"]=1;
    keys["Active:"]=1; keys["Inactive:"]=1; keys["Active(anon):"]=1; keys["Inactive(anon):"]=1;
    keys["Active(file):"]=1; keys["Inactive(file):"]=1; keys["Unevictable:"]=1; keys["Mlocked:"]=1;
    keys["AnonPages:"]=1; keys["Mapped:"]=1; keys["Shmem:"]=1; keys["KReclaimable:"]=1;
    keys["Slab:"]=1; keys["SReclaimable:"]=1; keys["SUnreclaim:"]=1;
    keys["KernelStack:"]=1; keys["PageTables:"]=1; keys["Percpu:"]=1; keys["VmallocUsed:"]=1;
}
$1 in keys {
    printf "  %-18s %10d kB (%7.1f MiB)\n", $1, $2, $2/1024.0
    vals[$1] = $2
}
END {
    if ("MemTotal:" in vals && "MemAvailable:" in vals) {
        used = vals["MemTotal:"] - vals["MemAvailable:"]
        printf "  %-18s %10d kB (%7.1f MiB)\n", "Total-Available:", used, used/1024.0
    }
}
' /proc/meminfo

TMP1=$(mktemp)
TMP2=$(mktemp)
UT1=$(mktemp)
UT2=$(mktemp)
PROC_TABLE=$(mktemp)
trap 'rm -f "$TMP1" "$TMP2" "$UT1" "$UT2" "$PROC_TABLE"' EXIT

# find compositor PID (handles NixOS .<name>-wrapped truncation to 15 chars)
CPID=""
for p in /proc/[0-9]*; do
    pid=${p#/proc/}
    comm=$(cat "$p/comm" 2>/dev/null || true)
    if [ "$comm" = "$COMP" ] || [ "$comm" = "$(printf '.%s-wrapped' "$COMP" | cut -c1-15)" ]; then
        CPID="$pid"
        break
    fi
done

snap_ctx() {
    for p in /proc/[0-9]*; do
        pid=${p#/proc/}
        [ -r "$p/status" ] || continue
        awk -v pid="$pid" '
            /^voluntary_ctxt_switches:/ { v=$2 }
            /^nonvoluntary_ctxt_switches:/ { nv=$2 }
            END { printf "%s\t%d\t%d\n", pid, v+0, nv+0 }
        ' "$p/status" 2>/dev/null
    done
}

snap_threads() {
    [ -n "$CPID" ] || return
    for t in /proc/"$CPID"/task/*; do
        tid=$(basename "$t")
        tcomm=$(cat "$t/comm" 2>/dev/null || true)
        awk -v tid="$tid" -v tc="$tcomm" '
            /^voluntary_ctxt_switches:/ { v=$2 }
            /^nonvoluntary_ctxt_switches:/ { nv=$2 }
            END { printf "%s\t%d\t%d\t%s\n", tid, v+0, nv+0, tc }
        ' "$t/status" 2>/dev/null
    done
}

snap_ctx > "$TMP1"
snap_threads > "$UT1"
sleep "$SECS"
snap_ctx > "$TMP2"
snap_threads > "$UT2"

for p in /proc/[0-9]*; do
    pid=${p#/proc/}
    [ -r "$p/status" ] || continue
    comm=$(cat "$p/comm" 2>/dev/null | tr '\t\n' '  ')
    cmd=$(tr '\0' ' ' < "$p/cmdline" 2>/dev/null | head -c 105 | tr '\t\n' '  ')
    [ -z "$cmd" ] && cmd="[$comm]"
    st=$(awk '
        /^Uid:/ { uid=$2 }
        /^Threads:/ { thr=$2 }
        /^VmRSS:/ { rss=$2 }
        /^RssAnon:/ { anon=$2 }
        /^RssFile:/ { file=$2 }
        /^RssShmem:/ { shm=$2 }
        /^VmSwap:/ { swp=$2 }
        END { printf "%d\t%d\t%d\t%d\t%d\t%d\t%d", uid+0, thr+0, rss+0, anon+0, file+0, shm+0, swp+0 }
    ' "$p/status" 2>/dev/null)
    [ -z "$st" ] && continue
    pss="-1"
    if [ -r "$p/smaps_rollup" ]; then
        pss=$(awk '/^Pss:/ { print $2; exit }' "$p/smaps_rollup" 2>/dev/null || echo "-1")
        [ -z "$pss" ] && pss="-1"
    fi
    printf "%s\t%s\t%s\t%s\t%s\n" "$pid" "$pss" "$st" "$comm" "$cmd" >> "$PROC_TABLE"
done

echo ""
echo "=== 2. TOP 30 PROCESSES BY PSS (or VmRSS* if unreadable/root) ==="
awk -F'\t' -v secs="$SECS" -v excl="$EXCL" '
ARGIND==1 { v1[$1]=$2+0; nv1[$1]=$3+0; next }
ARGIND==2 {
    dv=$2+0 - v1[$1]; dnv=$3+0 - nv1[$1]
    if (dv<0) dv=0; if (dnv<0) dnv=0
    ctx[$1] = (dv+dnv)/secs
    next
}
{
    pid=$1; pss=$2+0; uid=$3+0; thr=$4+0; rss=$5+0; anon=$6+0; file=$7+0; shm=$8+0; swp=$9+0; comm=$10; cmd=$11
    if (rss == 0) next
    if (excl != "" && tolower(comm " " cmd) ~ tolower(excl)) {
        ex_cnt++; ex_pss += (pss>=0 ? pss : rss); ex_rss += rss; ex_anon += anon
        next
    }
    tot++
    if (pss >= 0) {
        eff=pss; mark=" "; user_pss += pss; user_cnt++
    } else {
        eff=rss; mark="*"; root_rss += rss; root_anon += anon; root_cnt++
    }
    rows[tot] = sprintf("%010d\t%7d %5d %7.1fM%s %7.1fM %6.1fM %6.1fM %4d %7.1f  %-18s %s",
        eff, pid, uid, eff/1024.0, mark, rss/1024.0, anon/1024.0, shm/1024.0, thr, ctx[pid]+0, comm, cmd)
}
END {
    if (excl != "") {
        printf "Excluded (%s): %d procs, PSS=%.1f MiB (VmRSS=%.1f MiB, Anon=%.1f MiB)\n", excl, ex_cnt, ex_pss/1024.0, ex_rss/1024.0, ex_anon/1024.0
    } else {
        printf "Excluded: none\n"
    }
    printf "Included (>0 RSS): %d procs | User PSS=%.1f MiB (%d procs) | Root VmRSS=%.1f MiB (%d procs, Anon=%.1f MiB)\n",
        tot, user_pss/1024.0, user_cnt, root_rss/1024.0, root_cnt, root_anon/1024.0
    printf "Est. total userspace PSS: ~%.0f-%.0f MiB\n\n", (user_pss + root_rss*0.55)/1024.0, (user_pss + root_rss*0.75)/1024.0
    printf "%7s %5s %9s %8s %7s %7s %4s %7s  %-18s %s\n", "PID", "UID", "PSS/RSS*", "VmRSS", "Anon", "Shmem", "Thr", "Ctx/s", "COMM", "CMDLINE"
    for (i=1; i<=tot; i++) print rows[i]
}
' "$TMP1" "$TMP2" "$PROC_TABLE" | (
    for _ in 1 2 3 4 5; do IFS= read -r l; echo "$l"; done
    sort -rn | head -n 30 | cut -f2-
)

echo ""
echo "=== 3. SERVICE GROUPS ==="
awk -F'\t' -v excl="$EXCL" -v comp="$COMP" '
{
    comm=$10; cmd=$11; rss=$5+0
    if (rss == 0) next
    lc = tolower(comm " " cmd)
    if (excl != "" && lc ~ tolower(excl)) next
    val = ($2+0 >= 0) ? $2+0 : rss
    if (lc ~ /xwayland/) g["XWayland"] += val
    else if (lc ~ /speech-dispatch|sd_|mbrola/) g["speech-dispatcher"] += val
    else if (lc ~ /gvfs/) g["gvfs (all)"] += val
    else if (lc ~ /xdg-desktop-portal|xdg-document-portal|xdg-permission-store|fusermount3/) g["xdg-portals (all)"] += val
    else if (lc ~ /pipewire|wireplumber/) g["pipewire+wireplumber"] += val
    else if (lc ~ tolower(comp)) g[comp " (userspace)"] += val
    else if (lc ~ /amane/) g["amane-shell"] += val
    else if (lc ~ /tailscale/) g["tailscaled (root RSS*)"] += val
    else if (lc ~ /nix-daemon/) g["nix-daemon (root RSS*)"] += val
    else if (lc ~ /fprintd/) g["fprintd (root RSS*)"] += val
    else if (lc ~ /ananicy/) g["ananicy-cpp (root RSS*)"] += val
    else if (lc ~ /networkmanager|wpa_supplicant|iwd/) g["network (root RSS*)"] += val
    else if (lc ~ /polkit/) g["polkitd+agent"] += val
    else if (lc ~ /udisks|upower|accounts-daemon|power-profiles|bluetoothd|acpid/) g["desktop-hw-daemons (root RSS*)"] += val
    else if (lc ~ /systemd|greetd|dbus-broker|nsncd/) g["core-systemd+greetd+dbus (RSS*)"] += val
    else g["other"] += val
}
END {
    for (k in g) printf "  %-34s %6.1f MiB\n", k, g[k]/1024.0
}
' "$PROC_TABLE" | sort -k2 -rn

echo ""
echo "=== 4. COMPOSITOR DETAILED ($COMP, PID ${CPID:-none}) ==="
if [ -n "$CPID" ]; then
    echo "Cmdline: $(tr '\0' ' ' < /proc/$CPID/cmdline 2>/dev/null)"
    echo "MALLOC_CONF: $(tr '\0' '\n' < /proc/$CPID/environ 2>/dev/null | grep -E '^MALLOC_CONF=' || echo '<unset>')"
    grep -E "^(Threads|VmRSS|RssAnon|RssFile|RssShmem|VmSwap):" "/proc/$CPID/status" 2>/dev/null || true
    echo "-- smaps_rollup --"
    grep -E "^(Rss|Pss|Pss_Dirty|Pss_Anon|Pss_File|Pss_Shmem|Shared_Clean|Shared_Dirty|Private_Clean|Private_Dirty|Swap):" "/proc/$CPID/smaps_rollup" 2>/dev/null || true
    echo "-- per-thread wakeups (${SECS}s) --"
    awk -F'\t' -v secs="$SECS" '
        ARGIND==1 { v1[$1]=$2+0; nv1[$1]=$3+0; next }
        {
            dv=$2+0 - v1[$1]; dnv=$3+0 - nv1[$1]
            if (dv<0) dv=0; if (dnv<0) dnv=0
            printf "  TID=%-7s %-20s %7.1f/s (vol=%6.1f, nonvol=%5.1f)\n", $1, $4, (dv+dnv)/secs, dv/secs, dnv/secs
        }
    ' "$UT1" "$UT2"
    echo "-- smaps categorized --"
    awk '
    function flush() {
        if (!in_map) return
        cat = "other_files"
        if (name == "[heap]") cat = "heap"
        else if (name ~ /^\[stack/) cat = "stack"
        else if (name == "") cat = "anon_mmap"
        else if (name ~ /memfd:/) cat = "memfd_shm"
        else if (name ~ /\/dev\/shm|wl_shm|wayland/) cat = "dev_shm_wayland"
        else if (name ~ /\/dev\/dri|dmabuf|i915|amdgpu|xe|drm/) cat = "drm_gpu_mmap"
        else if (name ~ /\.so(\.|$)/) cat = "shared_libs"
        else if (name ~ /\.(ttf|otf|ttc|woff2?)$|\/fonts\/|fontconfig/) cat = "fonts"
        else if (name ~ /^\[/) cat = "kernel_special"
        c_rss[cat] += rss; c_pss[cat] += pss; c_pd[cat] += pd; c_cnt[cat]++
    }
    /^[0-9a-f]+-[0-9a-f]+ / {
        flush(); in_map=1; rss=0; pss=0; pd=0
        if (NF>=6) { $1=$2=$3=$4=$5=""; sub(/^[ \t]+/, ""); name=$0 } else name=""
        next
    }
    /^Rss:/ { rss=$2 }
    /^Pss:/ { pss=$2 }
    /^Private_Dirty:/ { pd=$2 }
    END {
        flush()
        for (c in c_cnt)
            printf "  %-18s PSS=%6.2fM  RSS=%6.2fM  PrivDirty=%6.2fM  maps=%d\n", c, c_pss[c]/1024.0, c_rss[c]/1024.0, c_pd[c]/1024.0, c_cnt[c]
    }
    ' "/proc/$CPID/smaps" 2>/dev/null | sort -t= -k2 -rn
    echo "-- top shared libs (by RSS) --"
    awk '
    function flush() {
        if (!in_map || name !~ /\.so(\.|$)/) return
        sub(/.*\//, "", name)
        l_pss[name] += pss; l_rss[name] += rss; l_pd[name] += pd
    }
    /^[0-9a-f]+-[0-9a-f]+ / {
        flush(); in_map=1; rss=0; pss=0; pd=0
        if (NF>=6) { $1=$2=$3=$4=$5=""; sub(/^[ \t]+/, ""); name=$0 } else name=""
        next
    }
    /^Rss:/ { rss=$2 } /^Pss:/ { pss=$2 } /^Private_Dirty:/ { pd=$2 }
    END {
        flush()
        for (n in l_rss) if (l_rss[n] >= 512)
            printf "%010d  PSS=%6.2fM  RSS=%6.2fM  PD=%5.2fM  %s\n", l_rss[n], l_pss[n]/1024.0, l_rss[n]/1024.0, l_pd[n]/1024.0, n
    }
    ' "/proc/$CPID/smaps" 2>/dev/null | sort -rn | head -n 10 | cut -c13-
    echo "-- DMABUF fds grouped by size & exporter --"
    for fd in /proc/"$CPID"/fd/*; do
        tgt=$(readlink "$fd" 2>/dev/null || continue)
        case "$tgt" in
            *dmabuf*)
                fn=$(basename "$fd")
                awk '/^size:/ { sz=$2 } /^exp_name:/ { expn=$2 } /^ino:/ { ino=$2 } END { printf "%s\t%s\t%s\n", sz+0, expn, ino }' "/proc/$CPID/fdinfo/$fn" 2>/dev/null
                ;;
        esac
    done | awk -F'\t' '
    {
        sz=$1+0; expn=$2; ino=$3; total_fds++; total_bytes += sz
        if (!(ino in seen)) { seen[ino]=1; uniq_cnt++; uniq_bytes += sz; by_sz[sz " (" expn ")"]++ }
    }
    END {
        printf "  Total dmabuf FDs: %d (sum=%.1f MiB) | Unique inodes: %d (sum=%.1f MiB)\n", total_fds, total_bytes/1048576.0, uniq_cnt, uniq_bytes/1048576.0
        for (k in by_sz) { split(k, a, " "); printf "    %3d x %7.2f MiB  %s\n", by_sz[k], a[1]/1048576.0, k }
    }
    ' | sort -k3 -rn
fi

echo ""
echo "=== 5. DRM / GPU MEMORY ACROSS ALL READABLE CLIENTS (fdinfo) ==="
for p in /proc/[0-9]*; do
    pid=${p#/proc/}
    [ -r "$p/fdinfo" ] || continue
    comm=$(cat "$p/comm" 2>/dev/null || continue)
    out=$(grep -l "^drm-" "$p"/fdinfo/* 2>/dev/null | while read -r f; do
        awk -v pid="$pid" -v comm="$comm" '
            /^drm-client-id:/ { cid=$2 }
            /^drm-driver:/ { drv=$2 }
            /^drm-(total|shared|resident|active|memory)-/ { gsub(/:/, "", $1); mem = mem " " $1 "=" $2 $3 }
            END {
                if (mem ~ /[1-9]/) printf "%s\tPID=%-7s %-18s drv=%-6s cid=%-5s%s\n", cid, pid, comm, drv, cid, mem
            }
        ' "$f"
    done | sort -u -t$'\t' -k1,1 | cut -f2-)
    [ -n "$out" ] && echo "$out"
done

echo ""
echo "=== 6. RUNNING SYSTEMD SERVICES ==="
echo "-- System services --"
systemctl list-units --type=service --state=running --no-pager --no-legend 2>/dev/null | awk '{print "  " $1}'
echo "-- User services --"
systemctl --user list-units --type=service --state=running --no-pager --no-legend 2>/dev/null | awk '{print "  " $1}'
