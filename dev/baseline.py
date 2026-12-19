#!/usr/bin/env python3
"""idle baseline: memory, wakeups, cpu and gpu sleep, and battery draw, all over one window

    dev/baseline.py [seconds, default 300] [label]
    sudo dev/baseline.py ...    adds the processor's own energy counters, how deep the whole processor package sleeps,
                                and the true memory share (PSS) of root's programs

for a baseline: close Claude, unplug, use the same brightness and power profile as last time, and leave it alone until
it's done. the result is printed and saved to ~/baseline-<label>-<date>.txt, owned by you with sudo too. it only reads
/proc and /sys, from one process that sleeps in between, so it hardly disturbs what it measures
"""
import glob
import os
import pwd
import re
import sys
import time

SECS = int(sys.argv[1]) if len(sys.argv) > 1 else 300
LABEL = sys.argv[2] if len(sys.argv) > 2 else time.strftime("%H%M")
HZ = os.sysconf("SC_CLK_TCK")
ROOT = os.geteuid() == 0
OWNER = pwd.getpwnam(os.environ["SUDO_USER"]) if ROOT and "SUDO_USER" in os.environ else pwd.getpwuid(os.getuid())
lines = []


def say(text=""):
    print(text, flush=True)
    lines.append(text)


def read(path, default=None):
    try:
        with open(path) as f:
            return f.read().strip()
    except (OSError, UnicodeDecodeError):
        return default


def num(path):
    v = read(path)
    return int(v) if v and v.lstrip("-").isdigit() else None


def procs():
    """pid -> (name, cpu ticks, switches summed over every thread, start time)"""
    out = {}
    for d in glob.glob("/proc/[0-9]*"):
        stat = read(d + "/stat")
        if not stat:
            continue
        rest = stat.rsplit(")", 1)[1].split()
        sw = 0
        for t in glob.glob(d + "/task/*/status"):
            sw += sum(int(x) for x in re.findall(r"ctxt_switches:\s+(\d+)", read(t, "")))
        cmd = (read(d + "/cmdline", "") or "").replace("\0", " ")
        name = stat[stat.index("(") + 1 : stat.rindex(")")]
        exe = cmd.split(" ")[0]
        if "claude" in cmd.lower():
            name = "[Claude] " + name
        out[int(d[6:])] = (name, int(rest[11]) + int(rest[12]), sw, rest[19], bool(exe))
    return out


def cstates():
    out = {}
    for d in glob.glob("/sys/devices/system/cpu/cpu[0-9]*/cpuidle/state*"):
        n = read(d + "/name")
        out[n] = out.get(n, 0) + (num(d + "/time") or 0)
    return out


def rc6():
    for p in glob.glob("/sys/class/drm/card*/gt/gt0/rc6_residency_ms"):
        return num(p)


def rapl():
    out = {}
    for d in glob.glob("/sys/class/powercap/intel-rapl:*"):
        e = num(d + "/energy_uj")
        if e is not None:
            out[read(d + "/name")] = (e, num(d + "/max_energy_range_uj"))
    return out


def package():
    """how long the whole package has spent in each sleep state, in microseconds (root only)"""
    text = read("/sys/kernel/debug/pmc_core/package_cstate_show") or ""
    return {k: int(v) for k, v in re.findall(r"^Package (\S+)\s*:\s*(\d+)", text, re.M)}


def irqs():
    out = {}
    table = read("/proc/interrupts").splitlines()
    n = len(table[0].split())
    for l in table[1:]:
        k, *v = l.split()
        counts = [int(x) for x in v[:n] if x.isdigit()]
        out[k.rstrip(":") + " " + " ".join(v[n:])[-40:]] = sum(counts)
    return out


def ctxt():
    return int(re.search(r"^ctxt (\d+)", read("/proc/stat"), re.M)[1])


def memory():
    m = {k: int(v) for k, v in re.findall(r"^(\S+):\s+(\d+)", read("/proc/meminfo"), re.M)}
    rows = {}
    for d in glob.glob("/proc/[0-9]*"):
        roll, st = read(d + "/smaps_rollup"), read(d + "/status")
        if not st or "VmRSS" not in st:
            continue
        pss = re.search(r"^Pss:\s+(\d+)", roll or "", re.M)
        kb = int(pss[1]) if pss else int(re.search(r"VmRSS:\s+(\d+)", st)[1])
        cmd = (read(d + "/cmdline", "") or "").lower()
        name = "[Claude]" if "claude" in cmd else read(d + "/comm")
        r = rows.setdefault((name, bool(pss)), [0, 0])
        r[0] += kb
        r[1] += 1
    return m, rows


if any("claude-desktop" in (read(d + "/cmdline") or "") for d in glob.glob("/proc/[0-9]*")):
    say("note: Claude is running, so this isn't an idle reading")
if not any(read(b + "/status") == "Discharging" for b in glob.glob("/sys/class/power_supply/BAT*")):
    say("note: not running on battery, so there's no battery draw to measure")
print(f"settling for 10 s, then measuring for {SECS} s. don't touch anything", flush=True)
time.sleep(10)
bat = (glob.glob("/sys/class/power_supply/BAT*") or [None])[0]
p0, c0, r0, e0, i0, x0, t0 = procs(), cstates(), rc6(), rapl(), irqs(), ctxt(), time.monotonic()
k0 = package()
steps, gauge = [], []
while time.monotonic() - t0 < SECS:
    if bat:
        e = num(bat + "/energy_now")
        if not steps or steps[-1][1] != e:
            steps.append((time.monotonic(), e))
        gauge.append(num(bat + "/power_now") or 0)
    time.sleep(2)
dt = time.monotonic() - t0
k1 = package()
x1, i1, e1, r1, c1, p1 = ctxt(), irqs(), rapl(), rc6(), cstates(), procs()
m, rows = memory()

ncpu = os.cpu_count()
say(f"== {time.strftime('%F %T')}  label: {LABEL}  {dt:.0f} s  up {float(read('/proc/uptime').split()[0]) / 60:.0f} min")
say(f"cpu energy preference: {read('/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference')}   brightness: "
    + " ".join(f"{read(b + '/brightness')}/{read(b + '/max_brightness')}" for b in glob.glob("/sys/class/backlight/*")))
if bat:
    say(f"battery: {read(bat + '/status')} {read(bat + '/capacity')}%")
    if read(bat + "/status") == "Discharging" and len(steps) > 3:
        s = steps[1:]
        say(f"draw: {(s[0][1] - s[-1][1]) * 3.6 / (s[-1][0] - s[0][0]):.0f} mW from energy used over "
              f"{s[-1][0] - s[0][0]:.0f} s ({len(s)} steps); gauge said {sum(gauge) / len(gauge) / 1000:.0f} mW")
for k in e0:
    say(f"  {k}: {((e1[k][0] - e0[k][0]) % e0[k][1]) / dt / 1000:.0f} mW")
if not e0:
    say("  (processor energy counters need sudo)")
say("cpu sleep: " + "  ".join(f"{k} {(c1[k] - c0[k]) / dt / ncpu / 1e4:.1f}%" for k in c0))
if k0:
    say("whole package asleep: " + "  ".join(f"{k} {(k1[k] - k0[k]) / dt / 1e4:.1f}%" for k in k0))
if r0 is not None:
    say(f"gpu asleep (RC6): {(r1 - r0) / dt / 10:.1f}%")
say(f"context switches, whole system: {(x1 - x0) / dt:.0f}/s")
say("top interrupts: " + "; ".join(f"{k.strip()} {v / dt:.0f}/s" for k, v in
      sorted(((k, i1[k] - i0.get(k, 0)) for k in i1), key=lambda x: -x[1])[:6]))

agg = {}
for pid, (name, cpu, sw, start, user) in p1.items():
    o = p0.get(pid)
    if o and o[3] == start and pid != os.getpid():
        a = agg.setdefault(name if user else "[kernel]", [0, 0])
        a[0] += sw - o[2]
        a[1] += cpu - o[1]
say("\nwakeups/s   cpu%   (all threads)")
for k, (s, c) in sorted(agg.items(), key=lambda x: -x[1][0])[:16]:
    say(f"{s / dt:8.1f} {c / HZ / dt * 100:6.2f}   {k}")
u = [v for k, v in agg.items() if "[" not in k]
say(f"{sum(s for s, _ in u) / dt:8.1f} {sum(c for _, c in u) / HZ / dt * 100:6.2f}   TOTAL without Claude and the kernel")

say(f"\nmemory used: {(m['MemTotal'] - m['MemAvailable']) / 1024:.0f} MiB   shmem {m['Shmem'] / 1024:.0f}   "
      f"slab {m['Slab'] / 1024:.0f}   swap {(m['SwapTotal'] - m['SwapFree']) / 1024:.0f}")
say("MiB  (PSS; * = RSS, reads high, needs sudo for PSS)")
for (n, ok), (kb, c) in sorted(rows.items(), key=lambda x: -x[1][0])[:16]:
    say(f"{kb / 1024:8.1f}{' ' if ok else '*'} {n}" + (f" x{c}" if c > 1 else ""))

# as yourself again before writing, so the file is yours
if ROOT:
    os.setgroups([])
    os.setgid(OWNER.pw_gid)
    os.setuid(OWNER.pw_uid)
out = f"{OWNER.pw_dir}/baseline-{LABEL}-{time.strftime('%m%d-%H%M')}.txt"
with open(out, "w") as f:
    f.write("\n".join(lines) + "\n")
print(f"\nsaved to {out}")
