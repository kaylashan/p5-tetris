#!/usr/bin/env python3
"""
Builds one results table from every results/MODE-N/ directory.

Usage:
    python3 make_table.py [RESULTS_DIR] [CLIENT_LOG_DIR]

Server side (automatic):
    summary.json
    mem_peak.txt
    pidstat.log
    survived.json
    server.log

Client side (optional):
    load-MODE-N.log
    client-top-MODE-N.log

Copy client logs into RESULTS_DIR/MODE-N/ or pass the folder
that holds them as CLIENT_LOG_DIR.

Writes:
    results_table.csv
    Prints a markdown table.
"""

import csv
import json
import os
import re
import sys


res_dir = sys.argv[1] if len(sys.argv) > 1 else "results"
client_dir = sys.argv[2] if len(sys.argv) > 2 else None


def find(name, d):
    """Find a file in the run directory or optional client directory."""
    for base in filter(None, (d, client_dir)):
        p = os.path.join(base, name)
        if os.path.exists(p):
            return p
    return None


def server_cpu(path):
    """Average and peak summed %CPU of all tetris-server processes per sample."""
    per_sample = {}
    in_cpu_block = False

    with open(path, errors="replace") as f:
        for line in f:
            t = line.split()

            if not t or t[0] == "Average:":
                continue

            if "Command" in t:
                in_cpu_block = "%CPU" in t
                continue

            if in_cpu_block and t[-1] == "tetris-server":
                key = t[0] + (t[1] if t[1] in ("AM", "PM") else "")

                try:
                    per_sample[key] = (
                        per_sample.get(key, 0.0) + float(t[-3])
                    )
                except (ValueError, IndexError):
                    pass

    values = list(per_sample.values())

    return (
        (sum(values) / len(values), max(values))
        if values else (None, None)
    )


def client_cpu(path):
    """Average and peak CPU usage of load generator processes."""
    values = []

    with open(path, errors="replace") as f:
        for line in f:
            t = line.split()

            if len(t) >= 12 and t[-1].startswith("load-ge"):
                try:
                    values.append(float(t[8]))
                except ValueError:
                    pass

    return (
        (sum(values) / len(values), max(values))
        if values else (None, None)
    )


def load_log(path):
    """Extract average active population and error count from load-generator log."""
    with open(path, errors="replace") as f:
        text = f.read()

    active = re.search(
        r"Average active population:\s*([\d.]+)%",
        text
    )

    errors = re.search(
        r"^Errors:\s*(\d+)",
        text,
        re.M
    )

    return (
        float(active.group(1)) if active else None,
        int(errors.group(1)) if errors else None
    )


def match_stats(path):
    """
    Parse MATCH_STATS lines from server.log.

    Log format:
    MATCH_STATS game_id player1 player2 wait1 wait2 elo1 elo2 quality

    Returns averages across all successfully parsed matches.
    Waits are in seconds.
    """

    waits_1 = []
    waits_2 = []
    elos_1 = []
    elos_2 = []
    qualities = []

    with open(path, errors="replace") as f:
        for line in f:
            t = line.split()

            if len(t) != 9 or t[0] != "MATCH_STATS":
                continue

            try:
                waits_1.append(float(t[4]))
                waits_2.append(float(t[5]))
                elos_1.append(float(t[6]))
                elos_2.append(float(t[7]))
                qualities.append(float(t[8]))

            except ValueError:
                continue

    def avg(values):
        return sum(values) / len(values) if values else None

    return {
        "match_stats_count": len(qualities),
        "avg_wait_1_s": avg(waits_1),
        "avg_wait_2_s": avg(waits_2),
        "avg_elo_1": avg(elos_1),
        "avg_elo_2": avg(elos_2),
        "avg_match_quality": avg(qualities),
    }


# --------------------------------------------------
# Collect results from every MODE-N directory
# --------------------------------------------------

rows = []

for name in sorted(os.listdir(res_dir)):
    d = os.path.join(res_dir, name)

    m = re.fullmatch(r"(.+)-(\d+)", name)

    if not (m and os.path.exists(os.path.join(d, "summary.json"))):
        continue

    mode, n = m.group(1), int(m.group(2))

    with open(os.path.join(d, "summary.json")) as f:
        s = json.load(f)

    r = {
        "mode": mode,
        "N": n,
        "games": s["games"],
        "p99_lateness_ms": s["lateness_ms"]["p99"],
        "max_lateness_ms": s["lateness_ms"]["max"],
        "p99_interval_ms": s["interval_ms"]["p99"],
        "pct_ticks_over_1.5T": s["ticks_over_1.5T_pct"],
    }

    # Server memory
    mem_path = os.path.join(d, "mem_peak.txt")

    mm = (
        re.search(
            r"peak PSS ([\d.]+) MB",
            open(mem_path).read()
        )
        if os.path.exists(mem_path)
        else None
    )

    r["peak_mem_MB"] = float(mm.group(1)) if mm else None

    # Server CPU
    pidstat_path = os.path.join(d, "pidstat.log")

    r["avg_cpu_pct"], r["peak_cpu_pct"] = (
        server_cpu(pidstat_path)
        if os.path.exists(pidstat_path)
        else (None, None)
    )

    # Server survival
    survived_path = os.path.join(d, "survived.json")

    if os.path.exists(survived_path):
        with open(survived_path) as f:
            r["survived"] = json.load(f).get("server_survived")
    else:
        r["survived"] = None

    # Match statistics
    server_log_path = os.path.join(d, "server.log")

    if os.path.exists(server_log_path):
        r.update(match_stats(server_log_path))
    else:
        r.update({
            "match_stats_count": 0,
            "avg_wait_1_s": None,
            "avg_wait_2_s": None,
            "avg_elo_1": None,
            "avg_elo_2": None,
            "avg_match_quality": None,
        })

    # Client load-generator statistics
    load_path = find(f"load-{name}.log", d)

    r["active_pct"], r["errors"] = (
        load_log(load_path)
        if load_path
        else (None, None)
    )

    # Client CPU
    client_top_path = find(f"client-top-{name}.log", d)

    r["client_cpu_avg"], r["client_cpu_peak"] = (
        client_cpu(client_top_path)
        if client_top_path
        else (None, None)
    )

    rows.append(r)


# --------------------------------------------------
# Sort and write results
# --------------------------------------------------

if not rows:
    sys.exit(f"no results found in {res_dir}/")


order = {
    "async": 0,
    "threads": 1,
    "multi-process": 2,
}

rows.sort(
    key=lambda r: (
        order.get(r["mode"], 9),
        r["N"]
    )
)

cols = list(rows[0].keys())


# CSV output
with open("results_table.csv", "w", newline="") as f:
    w = csv.DictWriter(f, cols)
    w.writeheader()
    w.writerows(rows)


# Markdown table output
def fmt(x):
    if x is None:
        return "-"

    if isinstance(x, float):
        return f"{x:.2f}"

    return str(x)


print("| " + " | ".join(cols) + " |")
print("|" + "---|" * len(cols))

for r in rows:
    print("| " + " | ".join(fmt(r[c]) for c in cols) + " |")


print("\nwrote results_table.csv")
print("CPU is per core: 200 = both cores busy")
print("Match waits are in seconds.")
