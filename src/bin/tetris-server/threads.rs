use p5_tetris::bot::seed_bytes;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use p5_tetris::input::{Action, parse};
use p5_tetris::resources::Resources;
use p5_tetris::versus::Versus;
use super::common::{Config, GameLog, TICK, run_id, choose_match, match_quality};

// Bot statistics
#[derive(Clone, Debug)]
struct BotStats {
    elo: f64,
    wins: u32,
    losses: u32,
    draws: u32,
}

// Matchmaking
struct WaitingPlayer {
    username: String,
    sender: Sender<GameAssignment>,
    queued_at: Instant,
}

struct GameAssignment {
    player_id: usize,
    seed: u64,
    inputs: SharedInputs,
    frames: mpsc::Receiver<String>,
}

// Shared game inputs
struct GameInputs {
    slots: [Option<Action>; 2],
    disconnected: [bool; 2],
}

impl GameInputs {
    fn new() -> Self {
        Self {
            slots: [None, None],
            disconnected: [false, false],
        }
    }

    fn submit(&mut self, player: usize, action: Action) {
        if self.slots[player].is_none() {
            self.slots[player] = Some(action);
        }
    }

    fn take_actions(&mut self) -> [Action; 2] {
        [
            self.slots[0].take().unwrap_or(Action::E),
            self.slots[1].take().unwrap_or(Action::E),
        ]
    }
}

type SharedInputs = Arc<Mutex<GameInputs>>;

// Global server state
struct ServerState {
    bots: HashMap<String, BotStats>,
    queue: VecDeque<WaitingPlayer>,
    busy: HashSet<String>,
    next_game_id: u64,
}

type SharedState = Arc<Mutex<ServerState>>;

// Elo updates
fn update_ratings(state: &SharedState, players: &[String; 2], winner: Option<usize>) {
    let mut shared = state.lock().unwrap();

    let elo0 = shared.bots[&players[0]].elo;
    let elo1 = shared.bots[&players[1]].elo;

    let expected0 = 1.0 / (1.0 + 10.0_f64.powf((elo1 - elo0) / 400.0));
    let expected1 = 1.0 - expected0;
    let scores = match winner {
        Some(0) => [1.0, 0.0],
        Some(1) => [0.0, 1.0],
        _ => [0.5, 0.5],
    };

    let expected = [expected0, expected1];

    for i in 0..2 {
        if let Some(bot) = shared.bots.get_mut(&players[i]) {
            bot.elo += 32.0 * (scores[i] - expected[i]);

            match winner {
                Some(w) if w == i => bot.wins += 1,
                Some(_) => bot.losses += 1,
                None => bot.draws += 1,
            }
        }

        shared.busy.remove(&players[i]);
    }
}

// 60 Hz multiplayer game loop
fn run_game(
    res: &Resources,
    inputs: SharedInputs,
    config: &Config,
    senders: [SyncSender<String>; 2],
    state: SharedState,
    players: [String; 2],
    seed: u64,
    server_run_id: &str,
) {
    let mut game_res = res.clone();
    game_res.config.random_seed = seed_bytes(seed);
    let mut versus = Versus::new(&game_res);
    let mut log = GameLog::new(config.max_game_ticks);
    let start = Instant::now();
    let mut winner: Option<usize> = None;

    for tick in 0..config.max_game_ticks {
        let deadline = start + TICK * (tick as u32 + 1);

        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        log.woke(start.elapsed());

        let (actions, disconnected) = {
            let mut shared = inputs.lock().unwrap();

            (shared.take_actions(), shared.disconnected)
        };

        // Check whether either player disconnected
        match disconnected {
            [true, true] => {
                winner = None;
                break;
            }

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

        // Advance both Tetris games by one tick
        versus.tick(actions);
        log.applied(actions);

        // Send the actual applied actions to both players
        let frame = format!("FRAME {} {:?} {:?}\n", tick, actions[0], actions[1]);
        let mut failed = [false, false];
        for i in 0..2 {
            if senders[i].try_send(frame.clone()).is_err() {
                failed[i] = true;
            }
        }

        // A slow or disconnected client must not block the game.
        match failed {
            [true, true] => {
                winner = None;
                break;
            }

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

        // Check for top-out.
        if versus.over() {
            let p0_lost = versus.games[0].is_topped_out();
            let p1_lost = versus.games[1].is_topped_out();

            winner = match (p0_lost, p1_lost) {
                (true, true) => None,
                (true, false) => Some(1),
                (false, true) => Some(0),
                (false, false) => None,
            };

            break;
        }
    }

    let game_id = format!("{}-{}", server_run_id, seed);
    log.write(&game_id, seed, config.trace_dir.as_deref(), config.tick_stats.as_deref());

    // Update leaderboard and release busy players.
    update_ratings(&state, &players, winner);

    // Notify both players of the result.
    for i in 0..2 {
        let result = match winner {
            Some(w) if w == i => "WIN",
            Some(_) => "LOSS",
            None => "DRAW",
        };

        let _ = senders[i].try_send(format!("GAMEOVER {}\n", result));
    }

    println!(
        "Game finished: {} vs {}, winner: {:?}",
        players[0], players[1], winner
    );
}

// Handle a matched player's game connection
fn play_game(
    mut stream: TcpStream,
    mut reader: BufReader<TcpStream>,
    game: GameAssignment,
) -> io::Result<()> {
    let GameAssignment {
        player_id,
        seed,
        inputs,
        frames,
    } = game;

    // Send GAME_START 
    if let Err(e) = stream.write_all(format!("GAME_START {} {}\n", player_id, seed).as_bytes()) {
        inputs.lock().unwrap().disconnected[player_id] = true;
        return Err(e);
    }

    let reader_inputs = Arc::clone(&inputs);

    // Separate thread for incoming input
    let input_thread = thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let parts: Vec<&str> = line.split_whitespace().collect();

                    if let ["INPUT", action] = parts.as_slice() {
                        if action.len() == 1 {
                            if let Ok(actions) = parse(action) {
                                if actions.len() == 1 {
                                    reader_inputs.lock().unwrap().submit(player_id, actions[0]);
                                }
                            }
                        }
                    }
                }

                Err(_) => break,
            }
        }

        reader_inputs.lock().unwrap().disconnected[player_id] = true;
    });

    // Outgoing FRAME messages independent
    let result = (|| -> io::Result<()> {
        stream.set_write_timeout(Some(Duration::from_secs(1)))?;
        for frame in frames {
            stream.write_all(frame.as_bytes())?;
            if frame.starts_with("GAMEOVER") {
                break;
            }
        }

        Ok(())
    })();

    if result.is_err() {
        inputs.lock().unwrap().disconnected[player_id] = true;
    }

    // Wake the input thread if it is blocked on read_line().
    let _ = stream.shutdown(Shutdown::Both);

    let _ = input_thread.join();

    result
}

// Handle incoming commands
fn handle_client(
    mut stream: TcpStream,
    state: SharedState,
    resources: Arc<Resources>,
    config: Arc<Config>,
    server_run_id: Arc<String>,
) -> io::Result<()> {
    stream.set_nodelay(true)?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();

    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let response = match parts.as_slice() {

            ["REGISTER", username] => {
                let mut shared = state.lock().unwrap();

                if username.is_empty()
                    || username.len() > 32
                    || !username.is_ascii()
                    || shared.bots.contains_key(*username)
                {
                    "ERR\n".to_string()
                } else {
                    shared.bots.insert(
                        username.to_string(),
                        BotStats {
                            elo: 1000.0,
                            wins: 0,
                            losses: 0,
                            draws: 0,
                        },
                    );

                    "OK\n".to_string()
                }
            }

            ["LEADERBOARD"] => {
                let shared = state.lock().unwrap();
                let mut bots: Vec<_> = shared.bots.iter().collect();
                bots.sort_by(|a, b| b.1.elo.total_cmp(&a.1.elo).then_with(|| a.0.cmp(b.0)));
                let mut response = format!("LEADERBOARD {}\n", bots.len());
                for (i, (name, stats)) in bots.iter().enumerate() {
                    response.push_str(&format!(
                        "{} {} {:.3} {} {} {}\n",
                        i + 1,
                        name,
                        stats.elo,
                        stats.wins,
                        stats.losses,
                        stats.draws
                    ));
                }

                response
            }

            ["MATCHMAKE", username] => {
                let username = username.to_string();
                let (tx, rx) = mpsc::channel();
                let accepted = {
                    let mut shared = state.lock().unwrap();

                    if !shared.bots.contains_key(&username) || shared.busy.contains(&username) {
                        false
                    } else {
                        shared.busy.insert(username.clone());

                        shared.queue.push_back(WaitingPlayer {
                            username: username.clone(),
                            sender: tx,
                            queued_at: Instant::now(),
                        });

                        true
                    }
                };

                if !accepted {
                    "ERR\n".to_string()
                } else {
                    // Notify this player that they are waiting.
                    if let Err(e) = stream.write_all(b"QUEUING\n") {
                        let mut shared = state.lock().unwrap();

                        shared.queue.retain(|p| p.username != username);

                        shared.busy.remove(&username);

                        return Err(e);
                    }

                    // Check whether two players are free
                    loop {
                    let matched = {
                        let mut shared = state.lock().unwrap();

                        let candidates: Vec<(f64, Duration)> = shared.queue.iter()
                            .map(|p| (
                                shared.bots[&p.username].elo,
                                p.queued_at.elapsed()
                            ))
                            .collect();

                        if let Some((i, j)) = choose_match(&candidates) {
                            let p1 = shared.queue.remove(j).unwrap();
                            let p0 = shared.queue.remove(i).unwrap();

                            let elo0 = shared.bots[&p0.username].elo;
                            let elo1 = shared.bots[&p1.username].elo;

                            println!(
                                "MATCH_STATS {} {} {} {:.3} {:.3} {:.2} {:.2} {:.4}",
                                shared.next_game_id,
                                p0.username,
                                p1.username,
                                p0.queued_at.elapsed().as_secs_f64(),
                                p1.queued_at.elapsed().as_secs_f64(),
                                elo0,
                                elo1,
                                match_quality(elo0, elo1)
                            );

                            let seed = shared.next_game_id;
                            shared.next_game_id += 1;

                            Some((p0, p1, seed))
                        } else {
                            None
                        }
                    };

                    if let Some((p0, p1, seed)) = matched {
                        println!("Matched {} against {}", p0.username, p1.username);

                        let players = [p0.username.clone(), p1.username.clone()];

                        let inputs = Arc::new(Mutex::new(GameInputs::new()));

                        // Bounded frame channels.
                        let (frame_tx0, frame_rx0) = mpsc::sync_channel(120);

                        let (frame_tx1, frame_rx1) = mpsc::sync_channel(120);

                        if p0
                            .sender
                            .send(GameAssignment {
                                player_id: 0,
                                seed,
                                inputs: Arc::clone(&inputs),
                                frames: frame_rx0,
                            })
                            .is_err()
                        {
                            inputs.lock().unwrap().disconnected[0] = true;
                        }

                        if p1
                            .sender
                            .send(GameAssignment {
                                player_id: 1,
                                seed,
                                inputs: Arc::clone(&inputs),
                                frames: frame_rx1,
                            })
                            .is_err()
                        {
                            inputs.lock().unwrap().disconnected[1] = true;
                        }

                        let game_resources = Arc::clone(&resources);
                        let game_state = Arc::clone(&state);
                        let game_config = Arc::clone(&config);
                        let game_run_id = Arc::clone(&server_run_id);

                        // Launch one simulation thread per game.
                        thread::spawn(move || {
                            run_game(
                                &game_resources,
                                inputs,
                                &game_config,
                                [frame_tx0, frame_tx1],
                                game_state,
                                players,
                                seed,
                                game_run_id.as_str(),
                            );
                        });
                    }

                    // Wait for this player's game assignment
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(game) => {
                            return play_game(stream, reader, game);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break "ERR\n".to_string();
                        }
                    }
                    }
                }
            }

            _ => "ERR\n".to_string(),
        };

        stream.write_all(response.as_bytes())?;
    }

    Ok(())
}

// Main server
pub fn run(config: Config) -> io::Result<()> {
    let resources = Arc::new(
        Resources::load(&config.resources)
            .expect("Failed to load resources"),
    );

    let listener = TcpListener::bind(
        ("0.0.0.0", config.port)
    )?;

    let state = Arc::new(Mutex::new(ServerState {
        bots: HashMap::new(),
        queue: VecDeque::new(),
        busy: HashSet::new(),
        next_game_id: 0,
    }));

    let config = Arc::new(config);
    let server_run_id = Arc::new(run_id());

    println!("Threaded server listening on port {}", config.port);

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let state = Arc::clone(&state);
                let resources = Arc::clone(&resources);
                let config = Arc::clone(&config);
                let server_run_id = Arc::clone(&server_run_id);

                thread::spawn(move || {
                    if let Err(e) =
                        handle_client(stream, state, resources, config, server_run_id)
                    {
                        eprintln!("Client error: {e}");
                    }
                });
            }

            Err(e) => {
                eprintln!("Connection error: {e}");
            }
        }
    }

    Ok(())
}
