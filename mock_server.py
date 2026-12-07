import socket
import threading
import time

# ---- settings ----
PORT = 7878
PLAYER_ID = 0        # id the client is told it is
SEED = 42
TICKS = 600          # game length (600 ticks = 10 s at 60 Hz)
TICK_RATE = 60
OPP_ACTION = "E"     # what the fake opponent plays every tick
# ------------------

VALID = set("CWLRDHE")
registered = {}


def run_game(conn, state):
    conn.sendall(b"QUEUEING\n")
    time.sleep(0.5)
    conn.sendall(f"GAME_START {PLAYER_ID} {SEED}\n".encode())
    state["slot"] = None
    state["in_game"] = True

    period = 1.0 / TICK_RATE
    start = time.perf_counter()
    empty_ticks = 0
    applied = []

    for tick in range(TICKS):
        # wait for the tick boundary (server never waits on the client)
        target = start + tick * period
        delay = target - time.perf_counter()
        if delay > 0:
            time.sleep(delay)

        act = state["slot"]
        state["slot"] = None
        if act is None:
            act = "E"
            empty_ticks += 1
        applied.append(act)

        p0, p1 = (act, OPP_ACTION) if PLAYER_ID == 0 else (OPP_ACTION, act)
        try:
            conn.sendall(f"FRAME {tick} {p0} {p1}\n".encode())
        except OSError:
            print("client disconnected mid-game")
            state["in_game"] = False
            return

    state["in_game"] = False
    conn.sendall(b"GAMEOVER WIN\n")
    print(f"game done: {TICKS} ticks, {empty_ticks} ticks had no input (E applied)")
    print("first 40 applied actions:", "".join(applied[:40]))


def handle(conn, addr):
    print("connection from", addr)
    state = {"slot": None, "in_game": False}
    f = conn.makefile("r")
    try:
        for line in f:
            line = line.strip()
            parts = line.split(" ")
            cmd = parts[0] if parts else ""

            if state["in_game"]:
                # in game: only INPUT matters; malformed/unknown lines are ignored
                if cmd == "INPUT" and len(parts) == 2 and parts[1] in VALID:
                    if state["slot"] is None:
                        state["slot"] = parts[1]
                    # else: slot already full, discard
                continue

            if cmd == "REGISTER" and len(parts) == 2 and 1 <= len(parts[1]) <= 32:
                if parts[1] in registered:
                    conn.sendall(b"ERR\n")
                else:
                    registered[parts[1]] = True
                    conn.sendall(b"OK\n")
            elif cmd == "LEADERBOARD":
                names = sorted(registered)
                out = f"LEADERBOARD {len(names)}\n"
                for i, name in enumerate(names):
                    out += f"{i + 1} {name} 1000.000 0 0 0\n"
                conn.sendall(out.encode())
            elif cmd == "MATCHMAKE" and len(parts) == 2 and parts[1] in registered:
                threading.Thread(target=run_game, args=(conn, state), daemon=True).start()
            else:
                conn.sendall(b"ERR\n")
    finally:
        conn.close()
        print("closed", addr)


def main():
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", PORT))
    srv.listen()
    print("mock server on port", PORT)
    while True:
        conn, addr = srv.accept()
        conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        threading.Thread(target=handle, args=(conn, addr), daemon=True).start()


main()