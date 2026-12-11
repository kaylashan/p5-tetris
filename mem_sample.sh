#!/usr/bin/env bash
# Prints CSV: unix_time,procs,threads,pss_kb,rss_kb
# Summed over every process named tetris-server (the parent and, in
# multi-process mode, all game children). PSS splits shared pages between the
# processes that share them, so summing it does not double count.
INTERVAL=${1:-5}
echo "t,procs,threads,pss_kb,rss_kb"
while true; do
  pids=$(pgrep -x tetris-server)
  if [ -n "$pids" ]; then
    rollups=(); statuses=()
    for p in $pids; do rollups+=("/proc/$p/smaps_rollup"); statuses+=("/proc/$p/status"); done
    read -r pss rss < <(awk '/^Pss:/{p+=$2} /^Rss:/{r+=$2} END{print p+0, r+0}' "${rollups[@]}" 2>/dev/null)
    thr=$(awk '/^Threads:/{t+=$2} END{print t+0}' "${statuses[@]}" 2>/dev/null)
    echo "$(date +%s),$(echo $pids | wc -w),$thr,${pss:-0},${rss:-0}"
  fi
  sleep "$INTERVAL"
done