#!/usr/bin/env bash
# Run ONE measurement on the server VM.
#   usage: ./run_server.sh MODE N SECONDS [extra server flags...]
#   e.g.   ./run_server.sh async 1000 300
# Start the load generator on the client VM when it prints READY.
# Results go to results/MODE-N/  (summary.json, mem.csv, pidstat.log, vmstat.log, server.log)
# Set KEEP_STATS=1 to also keep the raw per-game tick files as stats.tgz.
set -u
MODE=$1; N=$2; DUR=$3; shift 3
HERE=$(cd "$(dirname "$0")" && pwd)
BIN=${BIN:-./target/release/tetris-server}
OUT=results/$MODE-$N
rm -rf "$OUT"; mkdir -p "$OUT/stats"; rm -f leaderboard.txt
ulimit -n "$(ulimit -Hn)" 2>/dev/null
df -h . | tail -1 | awk '{print "disk free: " $4}'

"$BIN" --mode "$MODE" --port 8080 --resources resources --tick-stats "$OUT/stats" "$@" \
  > "$OUT/server.log" 2>&1 &
SRV=$!
sleep 1
kill -0 $SRV 2>/dev/null || { echo "server failed to start:"; cat "$OUT/server.log"; exit 1; }

"$HERE/mem_sample.sh" 5 > "$OUT/mem.csv" &  MEM=$!
vmstat 5 > "$OUT/vmstat.log" &               VM=$!
PID=""
if command -v pidstat >/dev/null; then
  pidstat -C tetris-server -u -r 5 > "$OUT/pidstat.log" & PID=$!
else echo "pidstat not found (sudo apt install sysstat)"; fi

echo "READY: $MODE server on :8080, sampling for ${DUR}s. Start the load generator now (N=$N)."
for ((s=0; s<DUR; s+=10)); do
  sleep 10
  kill -0 $SRV 2>/dev/null || { echo "SERVER DIED at ~${s}s (see $OUT/server.log)"; break; }
done
ALIVE=yes; kill -0 $SRV 2>/dev/null || ALIVE=no

kill $MEM $VM $PID 2>/dev/null
kill $SRV 2>/dev/null; wait $SRV 2>/dev/null
pkill -x tetris-server 2>/dev/null   # leftover game processes, if any

echo "summarising tick stats (can take a while with many games)..."
python3 "$HERE/summarize.py" "$OUT/stats" ${EVERY:+--every $EVERY} > "$OUT/summary.json"
echo "{\"server_survived\": \"$ALIVE\"}" > "$OUT/survived.json"
awk -F, 'NR>1 && $4>m {m=$4; p=$2; t=$3} END{printf "peak PSS %.1f MB (procs=%d threads=%d)\n", m/1024, p, t}' "$OUT/mem.csv" | tee "$OUT/mem_peak.txt"
cat "$OUT/summary.json"
[ "${KEEP_STATS:-0}" = 1 ] && tar czf "$OUT/stats.tgz" -C "$OUT" stats
rm -rf "$OUT/stats"
echo "done: $OUT  (server survived: $ALIVE)"