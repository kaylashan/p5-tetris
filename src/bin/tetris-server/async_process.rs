use std::collections::{HashSet, VecDeque};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use p5_tetris::bot::seed_bytes;
use p5_tetris::input::Action;
use p5_tetris::resources::Resources;
use p5_tetris::versus::Versus;

use crate::common::{self, Config, GameLog, Leaderboard, TICK};

const MAX_LINE: usize = 1024;
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

// State

struct Waiting {
    name: String,
    tx: oneshot::Sender<Assignment>,
    queued_at: Instant,
}

struct Assignment {
    player: usize,
    seed: u64,
    inputs: Arc<Inputs>,
    frames: mpsc::Receiver<String>,
}

#[derive(Default)]
struct Inputs {
    slots: Mutex<[Option<Action>; 2]>,
    gone: [AtomicBool; 2],
}

impl Inputs {
    fn submit(&self, player: usize, action: Action) {
        let mut slots = self.slots.lock().unwrap();
        if slots[player].is_none() {
            slots[player] = Some(action);
        }
    }

    fn take(&self) -> [Action; 2] {
        let mut slots = self.slots.lock().unwrap();
        [0, 1].map(|i| slots[i].take().unwrap_or(Action::E))
    }

    fn mark_gone(&self, player: usize) {
        self.gone[player].store(true, Ordering::Relaxed);
    }

    fn gone(&self) -> [bool; 2] {
        [0, 1].map(|i| self.gone[i].load(Ordering::Relaxed))
    }
}

struct State {
    board: Leaderboard,
    queue: VecDeque<Waiting>,
    busy: HashSet<String>,
    next_game: u64,
}

type SharedState = Arc<Mutex<State>>;

struct Shared {
    config: Config,
    resources: Resources,
    run_id: String,
}

// Entry

pub fn run(config: Config) -> io::Result<()> {
    let resources = Resources::load(&config.resources).expect("failed to load resources");
    let board = Leaderboard::load(&config.leaderboard_file)?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(config, resources, board))
}

fn pair_up(st: &mut State, state: &SharedState, shared: &Arc<Shared>) {
    while st.queue.len() >= 2 {
        let candidates: Vec<(f64, Duration)> = st
            .queue
            .iter()
            .map(|w| (st.board.elo(&w.name).unwrap_or(1000.0), w.queued_at.elapsed()))
            .collect();
        let Some((i, j)) = common::choose_match(&candidates) else {
            return;
        };
        let b = st.queue.remove(j).unwrap();
        let a = st.queue.remove(i).unwrap();
        common::log_match(
            st.next_game,
            [a.name.as_str(), b.name.as_str()],
            [a.queued_at.elapsed(), b.queued_at.elapsed()],
            [st.board.elo(&a.name).unwrap_or(1000.0), st.board.elo(&b.name).unwrap_or(1000.0)],
        );
        start_game(st, state, shared, [a, b]);
    }
}


async fn serve(config: Config, resources: Resources, board: Leaderboard) -> io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", config.port)).await?;
    let state = Arc::new(Mutex::new(State {
        board,
        queue: VecDeque::new(),
        busy: HashSet::new(),
        next_game: 0,
    }));

    // Saver: copy under the lock, write to disk off the runtime.
    let saver_state = Arc::clone(&state);
    let path = config.leaderboard_file.clone();
    tokio::spawn(async move {
        loop {
            sleep(Duration::from_millis(500)).await;
            let snapshot = saver_state.lock().unwrap().board.snapshot();
            if let Some(contents) = snapshot {
                let path = path.clone();
                let _ = tokio::task::spawn_blocking(move || common::save(&path, &contents)).await;
            }
        }
    });

    eprintln!(
        "async server listening on port {} ({} worker threads)",
        config.port,
        tokio::runtime::Handle::current().metrics().num_workers()
    );
    let shared = Arc::new(Shared { config, resources, run_id: common::run_id() });

    let (match_state, match_shared) = (Arc::clone(&state), Arc::clone(&shared));
        tokio::spawn(async move {
            loop {
                sleep(Duration::from_millis(100)).await;
                {
                    let mut st = match_state.lock().unwrap();
                    pair_up(&mut st, &match_state, &match_shared);
                } // guard dropped before the next await
            }
        });

    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let state = Arc::clone(&state);
                let shared = Arc::clone(&shared);
                tokio::spawn(async move {
                    let _ = handle(stream, state, shared).await;
                });
            }
            Err(e) => {
                // Usually out of file descriptors; back off instead of spinning.
                eprintln!("accept: {e}");
                sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

// I/O helpers

async fn next_line(rd: &mut ReadHalf<'_>, buf: &mut Vec<u8>) -> io::Result<Option<String>> {
    loop {
        if let Some(end) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=end).collect();
            return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
        }
        if buf.len() > MAX_LINE {
            buf.clear(); // a flood with no newline
        }
        let mut chunk = [0u8; 1024];
        let n = rd.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

// False if the peer is dead or stopped reading for a second
async fn send(wr: &mut WriteHalf<'_>, msg: &str) -> bool {
    matches!(timeout(WRITE_TIMEOUT, wr.write_all(msg.as_bytes())).await, Ok(Ok(())))
}

// Connections

async fn handle(mut stream: TcpStream, state: SharedState, shared: Arc<Shared>) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let (mut rd, mut wr) = stream.split();
    let mut buf = Vec::new();

    while let Some(line) = next_line(&mut rd, &mut buf).await? {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let reply = match parts.as_slice() {
            ["REGISTER", name] => {
                let ok = state.lock().unwrap().board.register(name);
                if ok { "OK\n" } else { "ERR\n" }.to_string()
            }
            ["LEADERBOARD"] => state.lock().unwrap().board.render(),
            ["MATCHMAKE", name] => {
                let (tx, rx) = oneshot::channel();
                if !enqueue(&state, name, tx) {
                    "ERR\n".to_string()
                } else {
                    return queue_and_play(&mut rd, &mut wr, &mut buf, rx, &state, name).await;
                }
            }
            _ => "ERR\n".to_string(),
        };
        if !send(&mut wr, &reply).await {
            break;
        }
    }
    Ok(())
}

// OLD, FIFO 
/*
fn enqueue(
    state: &SharedState,
    shared: &Arc<Shared>,
    name: &str,
    tx: oneshot::Sender<Assignment>,
) -> bool {
    let mut st = state.lock().unwrap();
    if !st.board.contains(name) || st.busy.contains(name) {
        return false;
    }
    st.busy.insert(name.to_string());
    st.queue.push_back(Waiting { name: name.to_string(), tx });
    while st.queue.len() >= 2 {
        let a = st.queue.pop_front().unwrap();
        let b = st.queue.pop_front().unwrap();
        start_game(&mut st, state, shared, [a, b]);
    }
    true
} */ 

fn enqueue(state: &SharedState, name: &str, tx: oneshot::Sender<Assignment>) -> bool {
    let mut st = state.lock().unwrap();
    if !st.board.contains(name) || st.busy.contains(name) {
        return false;
    }
    st.busy.insert(name.to_string());
    st.queue.push_back(Waiting { name: name.to_string(), tx, queued_at: Instant::now() });
    true
}

fn start_game(st: &mut State, state: &SharedState, shared: &Arc<Shared>, pair: [Waiting; 2]) {
    let seed = st.next_game;
    st.next_game += 1;
    let inputs: Arc<Inputs> = Arc::default();
    let players = [pair[0].name.clone(), pair[1].name.clone()];

    let (tx0, rx0) = mpsc::channel(120);
    let (tx1, rx1) = mpsc::channel(120);
    for (player, (waiting, frames)) in pair.into_iter().zip([rx0, rx1]).enumerate() {
        let assignment = Assignment { player, seed, inputs: Arc::clone(&inputs), frames };
        if waiting.tx.send(assignment).is_err() {
            inputs.mark_gone(player);
        }
    }
    tokio::spawn(run_game(
        Arc::clone(shared),
        Arc::clone(state),
        inputs,
        [tx0, tx1],
        players,
        seed,
    ));
}


async fn queue_and_play(
    rd: &mut ReadHalf<'_>,
    wr: &mut WriteHalf<'_>,
    buf: &mut Vec<u8>,
    mut rx: oneshot::Receiver<Assignment>,
    state: &SharedState,
    name: &str,
) -> io::Result<()> {
    let mut assignment = None;
    if send(wr, "QUEUING\n").await {
        assignment = loop {
            tokio::select! {
                got = &mut rx => break got.ok(),
                line = next_line(rd, buf) => match line {
                    Ok(Some(_)) => {
                        if !send(wr, "ERR\n").await {
                            break None;
                        }
                    }
                    _ => break None,
                },
            }
        };
    }

    match assignment {
        Some(a) => play(rd, wr, buf, a).await,
        None => {
            leave_queue(state, name, &mut rx);
            Ok(())
        }
    }
}

fn leave_queue(state: &SharedState, name: &str, rx: &mut oneshot::Receiver<Assignment>) {
    {
        let mut st = state.lock().unwrap();
        if let Some(i) = st.queue.iter().position(|w| w.name == name) {
            st.queue.remove(i);
            st.busy.remove(name);
            return;
        }
    }
    if let Ok(a) = rx.try_recv() {
        a.inputs.mark_gone(a.player);
    }
}

async fn play(
    rd: &mut ReadHalf<'_>,
    wr: &mut WriteHalf<'_>,
    buf: &mut Vec<u8>,
    a: Assignment,
) -> io::Result<()> {
    let Assignment { player, seed, inputs, mut frames } = a;

    if !send(wr, &format!("GAME_START {player} {seed}\n")).await {
        inputs.mark_gone(player);
        return Ok(());
    }

    loop {
        tokio::select! {
            msg = frames.recv() => match msg {
                Some(m) => {
                    if !send(wr, &m).await {
                        inputs.mark_gone(player);
                        return Ok(());
                    }
                    if m.starts_with("GAMEOVER") {
                        break;
                    }
                }
                None => return Ok(()),
            },
            line = next_line(rd, buf) => match line {
                Ok(Some(l)) => {
                    if let Some(action) = common::parse_input(&l) {
                        inputs.submit(player, action);
                    }
                }
                _ => {
                    inputs.mark_gone(player);
                    return Ok(());
                }
            },
        }
    }

    let _ = wr.shutdown().await;
    let _ = timeout(Duration::from_secs(1), async {
        while let Ok(Some(_)) = next_line(rd, buf).await {}
    })
    .await;
    Ok(())
}

// Games

async fn run_game(
    shared: Arc<Shared>,
    state: SharedState,
    inputs: Arc<Inputs>,
    senders: [mpsc::Sender<String>; 2],
    players: [String; 2],
    seed: u64,
) {
    let max_ticks = shared.config.max_game_ticks;
    let mut res = shared.resources.clone();
    res.config.random_seed = seed_bytes(seed);
    let mut versus = Versus::new(&res);
    let mut log = GameLog::new(max_ticks);

    let start = Instant::now();
    let mut winner: Option<usize> = None;

    for tick in 0..max_ticks {
        sleep_until(start + TICK * (tick as u32 + 1)).await;
        log.woke(start.elapsed());

        let actions = inputs.take();
        match inputs.gone() {
            [true, true] => break,
            [true, false] => {
                winner = Some(1);
                break;
            }
            [false, true] => {
                winner = Some(0);
                break;
            }
            [false, false] => {}
        }

        versus.tick(actions);
        log.applied(actions);

        let frame = format!("FRAME {} {:?} {:?}\n", tick, actions[0], actions[1]);
        match [0, 1].map(|i| senders[i].try_send(frame.clone()).is_err()) {
            [true, true] => break,
            [true, false] => {
                winner = Some(1);
                break;
            }
            [false, true] => {
                winner = Some(0);
                break;
            }
            [false, false] => {}
        }

        if versus.over() {
            winner = match [0, 1].map(|i| versus.games[i].is_topped_out()) {
                [true, false] => Some(1),
                [false, true] => Some(0),
                _ => None,
            };
            break;
        }
    }

    let id = format!("{}-{seed}", shared.run_id);
    let trace_dir = shared.config.trace_dir.clone();
    let stats_dir = shared.config.tick_stats.clone();
    let _ = tokio::task::spawn_blocking(move || {
        log.write(&id, seed, trace_dir.as_deref(), stats_dir.as_deref());
    })
    .await;

    {
        let mut st = state.lock().unwrap();
        st.board.record(&players, winner);
        for name in &players {
            st.busy.remove(name);
        }
    }

    for (i, sender) in senders.iter().enumerate() {
        let _ = sender.try_send(format!("GAMEOVER {}\n", common::result_for(winner, i)));
    }
}