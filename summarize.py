#!/usr/bin/env python3
"""Summarise a --tick-stats directory.  usage: summarize.py DIR [--every N]

Each file has one line per tick:  k interval_us lateness_us
--every N reads every Nth line (use it when there are tens of millions)."""
import glob, json, os, sys
from collections import Counter

def pct(hist, q, width):
    total = sum(hist.values())
    if not total:
        return float("nan")
    target, seen = q * total, 0
    for b in sorted(hist):
        seen += hist[b]
        if seen >= target:
            return (b * width + width / 2) / 1000.0  # ms
    return float("nan")

def main():
    args = sys.argv[1:]
    every = int(args[args.index("--every") + 1]) if "--every" in args else 1
    d = args[0]
    W = 50  # histogram bucket width in microseconds
    inter, late, final_late = Counter(), Counter(), Counter()
    ticks = games = slow = 0
    mx_i = mx_l = 0
    T = 1_000_000 / 60
    for path in glob.glob(os.path.join(d, "*.txt")):
        games += 1
        last = None
        with open(path) as f:
            for n, line in enumerate(f):
                if n % every:
                    continue
                parts = line.split()
                if len(parts) != 3:
                    continue
                i, l = int(parts[1]), int(parts[2])
                inter[i // W] += 1; late[l // W] += 1
                ticks += 1
                mx_i = max(mx_i, i); mx_l = max(mx_l, l)
                slow += i > 1.5 * T
                last = l
        if last is not None:
            final_late[last // W] += 1
    out = {"games": games, "ticks_sampled": ticks}
    for name, h, mx in (("interval_ms", inter, mx_i), ("lateness_ms", late, mx_l)):
        out[name] = {"p50": pct(h, .5, W), "p95": pct(h, .95, W), "p99": pct(h, .99, W),
                     "p999": pct(h, .999, W), "max": mx / 1000.0}
    out["ticks_over_1.5T_pct"] = 100.0 * slow / ticks if ticks else float("nan")
    out["end_of_game_lateness_ms"] = {"p50": pct(final_late, .5, W), "p99": pct(final_late, .99, W)}
    print(json.dumps(out, indent=2))

main()