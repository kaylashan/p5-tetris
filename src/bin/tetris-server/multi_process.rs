use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use mio::net::TcpListener;
use mio::unix::pipe;
use mio::{Events, Interest, Poll, Token};

use p5_tetris::bot::seed_bytes;
use p5_tetris::input::Action;
use p5_tetris::resources::Resources;
use p5_tetris::versus::Versus;

use crate::common::{self, Config, GameLog, Leaderboard, TICK};

pub const CHILD_ARG: &str = "__game";

const LISTENER: Token = Token(0);
const MAX_LINE: usize = 1024;
const SAVE_EVERY: Duration = Duration::from_millis(500);

const MATCH_EVERY: Duration = Duration::from_millis(100); 
const MATCH_GAP: Duration = Duration::from_millis(20);

// Parent

struct Conn {
    stream: mio::net::TcpStream,
    inbuf: Vec<u8>,
    out: Vec<u8>,
    queued_as: Option<String>,
    queued_at: Instant,
}

impl Conn {
    fn flush(&mut self) -> bool {
        while !self.out.is_empty() {
            match self.stream.write(&self.out) {
                Ok(0) => return false,
                Ok(n) => {
                    self.out.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    }
}

struct Game {
    child: Child,
    pipe: pipe::Receiver,
    buf: Vec<u8>,
    players: [String; 2],
    recorded: bool,
}

struct Server {
    config: Config,
    poll: Poll,
    conns: HashMap<Token, Conn>,
    games: HashMap<Token, Game>,
    queue: VecDeque<Token>,
    board: Leaderboard,
    busy: HashSet<String>,
    next_token: usize,
    next_seed: u64,
    run_id: String,
    last_match: Instant, 
}

pub fn run(config: Config) -> io::Result<()> {
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let mut listener = TcpListener::bind(addr)?;
    let poll = Poll::new()?;
    poll.registry()
        .register(&mut listener, LISTENER, Interest::READABLE)?;

    let mut server = Server {
        board: Leaderboard::load(&config.leaderboard_file)?,
        config,
        poll,
        conns: HashMap::new(),
        games: HashMap::new(),
        queue: VecDeque::new(),
        busy: HashSet::new(),
        next_token: 1,
        next_seed: 0,
        run_id: common::run_id(),
        last_match: Instant::now(), 
    };
    eprintln!("multi-process server listening on {addr}");

    let mut events = Events::with_capacity(4096);
    let mut last_save = Instant::now();

    loop {
        match server.poll.poll(&mut events, Some(MATCH_EVERY)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }

        for event in &events {
            if server.games.contains_key(&event.token()) {
                server.read_game(event.token());
            }
        }
        for event in &events {
            let token = event.token();
            if event.is_writable() {
                server.flush(token);
            }
            if event.is_readable() || event.is_read_closed() || event.is_error() {
                server.read_conn(token);
            }
        }
        server.accept(&listener);
        server.matchmake();

        if last_save.elapsed() >= SAVE_EVERY {
            if let Some(contents) = server.board.snapshot() {
                common::save(&server.config.leaderboard_file, &contents);
            }
            last_save = Instant::now();
        }
    }
}

impl Server {
    fn token(&mut self) -> Token {
        let token = Token(self.next_token);
        self.next_token += 1;
        token
    }

    fn accept(&mut self, listener: &TcpListener) {
        loop {
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    if e.kind() != io::ErrorKind::WouldBlock {
                        eprintln!("accept: {e}");
                    }
                    return;
                }
            };
            let _ = stream.set_nodelay(true);
            let token = self.token();
            let interest = Interest::READABLE | Interest::WRITABLE;
            if let Err(e) = self.poll.registry().register(&mut stream, token, interest) {
                eprintln!("register: {e}");
                continue;
            }
            let conn = Conn { stream, inbuf: Vec::new(), out: Vec::new(), queued_as: None, queued_at: Instant::now() };
            self.conns.insert(token, conn);
        }
    }

    /// Drains the socket (mio is edge-triggered) and handles complete lines.
    fn read_conn(&mut self, token: Token) {
        let mut chunk = [0u8; 1024];
        loop {
            let Some(conn) = self.conns.get_mut(&token) else {
                return;
            };
            match conn.stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    conn.inbuf.extend_from_slice(&chunk[..n]);
                    while let Some(end) = conn.inbuf.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = conn.inbuf.drain(..=end).collect();
                        handle_line(
                            token,
                            conn,
                            &String::from_utf8_lossy(&line),
                            &mut self.board,
                            &mut self.busy,
                            &mut self.queue,
                        );
                    }
                    if conn.inbuf.len() > MAX_LINE || !conn.flush() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        self.close(token);
    }

    fn flush(&mut self, token: Token) {
        if self.conns.get_mut(&token).is_some_and(|c| !c.flush()) {
            self.close(token);
        }
    }

    fn close(&mut self, token: Token) {
        let Some(mut conn) = self.conns.remove(&token) else {
            return;
        };
        let _ = self.poll.registry().deregister(&mut conn.stream);
        if let Some(name) = conn.queued_as {
            self.queue.retain(|&t| t != token);
            self.busy.remove(&name);
        }
    }

    /// FIFO -- old 
    /*
    fn matchmake(&mut self) {
        loop {
            let mut ready = self
                .queue
                .iter()
                .copied()
                .filter(|t| self.conns[t].out.is_empty());
            let pair = match (ready.next(), ready.next()) {
                (Some(a), Some(b)) => [a, b],
                _ => return,
            };
            self.queue.retain(|t| !pair.contains(t));
            self.start_game(pair);
        }
    } */

    //NOT FIFO 
    fn matchmake(&mut self) {
        if self.queue.len() < 2 || self.last_match.elapsed() < MATCH_GAP {
            return;
        }
        self.last_match = Instant::now();

        // Only connections with nothing pending in `out` are eligible: the child must not
        // interleave its bytes with an unflushed parent reply.
        let mut eligible: Vec<Token> = self
            .queue
            .iter()
            .copied()
            .filter(|t| self.conns[t].out.is_empty())
            .collect();
        let mut candidates: Vec<(f64, Duration)> = eligible
            .iter()
            .map(|t| {
                let c = &self.conns[t];
                let elo = c.queued_as.as_deref().and_then(|n| self.board.elo(n)).unwrap_or(1000.0);
                (elo, c.queued_at.elapsed())
            })
            .collect();

        for _ in 0..16 {
            // spawn cost is serialized in this process, so cap pairs per pass
            let Some((i, j)) = common::choose_match(&candidates) else {
                return;
            };
            let pair = [eligible[i], eligible[j]]; // i < j: player 0 is the longer-waiting bot, as in threads.rs
            eligible.remove(j);
            eligible.remove(i);
            candidates.remove(j);
            candidates.remove(i);
            self.queue.retain(|t| !pair.contains(t));
            self.start_game(pair);
        }
    }

    fn start_game(&mut self, pair: [Token; 2]) {
        let mut conns = pair.map(|t| self.conns.remove(&t).expect("queued conn exists"));
        let players = [0, 1].map(|i| conns[i].queued_as.clone().expect("queued conn is named"));

        for conn in &mut conns {
            let _ = self.poll.registry().deregister(&mut conn.stream);
        }

        let seed = self.next_seed;
        self.next_seed += 1;
        let fds = [conns[0].stream.as_raw_fd(), conns[1].stream.as_raw_fd()];
        let game_id = format!("{}-{seed}", self.run_id);

        match self.spawn_child(fds, seed, &game_id) {
            Ok((child, mut pipe)) => {
                let elos = [0, 1].map(|i| self.board.elo(&players[i]).unwrap_or(1000.0));
                let waits = [conns[0].queued_at.elapsed(), conns[1].queued_at.elapsed()];
                common::log_match(seed, [players[0].as_str(), players[1].as_str()], waits, elos);
                let token = self.token();
                let watch = pipe.set_nonblocking(true).and_then(|()| {
                    self.poll
                        .registry()
                        .register(&mut pipe, token, Interest::READABLE)
                });
                if let Err(e) = watch {
                    eprintln!("watching game {game_id}: {e}");
                }
                let game = Game { child, pipe, buf: Vec::new(), players, recorded: false };
                self.games.insert(token, game);
            }
            Err(e) => {
                eprintln!("failed to start game: {e}");
                for (conn, name) in conns.iter_mut().zip(&players) {
                    let _ = conn.stream.write_all(b"ERR\n");
                    self.busy.remove(name);
                }
            }
        }
    }

    fn spawn_child(
        &self,
        fds: [RawFd; 2],
        seed: u64,
        game_id: &str,
    ) -> io::Result<(Child, pipe::Receiver)> {
        for fd in fds {
            if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } == -1 {
                return Err(io::Error::last_os_error());
            }
        }
        let dir = |d: &Option<PathBuf>| d.clone().unwrap_or_default();
        let mut child = Command::new(std::env::current_exe()?)
            .arg(CHILD_ARG)
            .args(fds.map(|fd| fd.to_string()))
            .arg(seed.to_string())
            .arg(self.config.max_game_ticks.to_string())
            .arg(&self.config.resources)
            .arg(game_id)
            .arg(dir(&self.config.trace_dir))
            .arg(dir(&self.config.tick_stats))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().expect("stdout is piped");
        Ok((child, pipe::Receiver::from(stdout)))
    }

    /// Records the result as soon as it arrives; reaps the child at EOF.
    fn read_game(&mut self, token: Token) {
        let Some(game) = self.games.get_mut(&token) else {
            return;
        };
        let mut chunk = [0u8; 64];
        let finished = loop {
            match game.pipe.read(&mut chunk) {
                Ok(0) => break true,
                Ok(n) => game.buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break false,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break true,
            }
        };

        if !game.recorded {
            let winner = match game.buf.as_slice() {
                b"RESULT 0\n" => Some(Some(0)),
                b"RESULT 1\n" => Some(Some(1)),
                b"RESULT D\n" => Some(None),
                _ => None,
            };
            if let Some(winner) = winner {
                game.recorded = true;
                self.board.record(&game.players, winner);
                for name in &game.players {
                    self.busy.remove(name);
                }
            }
        }

        if finished {
            let mut game = self.games.remove(&token).expect("looked up above");
            let _ = self.poll.registry().deregister(&mut game.pipe);
            let status = game.child.wait(); // reap, so no zombies
            if !game.recorded {
                eprintln!("game process died without a result: {status:?}");
                for name in &game.players {
                    self.busy.remove(name);
                }
            }
        }
    }
}

fn handle_line(
    token: Token,
    conn: &mut Conn,
    line: &str,
    board: &mut Leaderboard,
    busy: &mut HashSet<String>,
    queue: &mut VecDeque<Token>,
) {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let reply = match parts.as_slice() {
        // A queued connection may only wait.
        _ if conn.queued_as.is_some() => "ERR\n".to_string(),
        ["REGISTER", name] if board.register(name) => "OK\n".to_string(),
        ["LEADERBOARD"] => board.render(),
        ["MATCHMAKE", name] if board.contains(name) && !busy.contains(*name) => {
            busy.insert(name.to_string());
            queue.push_back(token);
            conn.queued_as = Some(name.to_string());
            conn.queued_at = Instant::now();
            "QUEUING\n".to_string()
        }
        _ => "ERR\n".to_string(),
    };
    conn.out.extend_from_slice(reply.as_bytes());
}

// Child

struct Player {
    stream: TcpStream,
    inbuf: Vec<u8>,
    out: Vec<u8>,
    gone: bool,
}

impl Player {
    fn new(fd: RawFd) -> io::Result<Self> {
        let stream = unsafe { TcpStream::from_raw_fd(fd) };
        stream.set_nonblocking(true)?;
        Ok(Self { stream, inbuf: Vec::new(), out: Vec::new(), gone: false })
    }

    fn take_input(&mut self) -> Option<Action> {
        let mut slot = None;
        let mut chunk = [0u8; 512];
        for _ in 0..8 {
            match self.stream.read(&mut chunk) {
                Ok(0) => {
                    self.gone = true;
                    break;
                }
                Ok(n) => {
                    self.inbuf.extend_from_slice(&chunk[..n]);
                    while let Some(end) = self.inbuf.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = self.inbuf.drain(..=end).collect();
                        let input = common::parse_input(&String::from_utf8_lossy(&line));
                        slot = slot.or(input);
                    }
                    if self.inbuf.len() > MAX_LINE {
                        self.inbuf.clear();
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    self.gone = true;
                    break;
                }
            }
        }
        slot
    }

    fn send(&mut self, message: &str) {
        self.out.extend_from_slice(message.as_bytes());
        while !self.out.is_empty() {
            match self.stream.write(&self.out) {
                Ok(n) if n > 0 => {
                    self.out.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                _ => {
                    self.gone = true;
                    return;
                }
            }
        }
        if self.out.len() > 8192 {
            self.gone = true;
        }
    }
}

pub fn run_child(args: Vec<OsString>) -> io::Result<()> {
    let [fd0, fd1, seed, max_ticks, resources, game_id, trace_dir, stats_dir] = &args[..] else {
        return Err(io::Error::other("bad game process arguments"));
    };
    let number = |s: &OsString| -> io::Result<u64> {
        s.to_str()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::other("bad number"))
    };
    let dir = |s: &OsString| (!s.is_empty()).then(|| PathBuf::from(s));

    let mut players = [
        Player::new(number(fd0)? as RawFd)?,
        Player::new(number(fd1)? as RawFd)?,
    ];
    let seed = number(seed)?;
    let max_ticks = number(max_ticks)? as usize;

    let mut res = Resources::load(Path::new(resources)).expect("failed to load resources");
    res.config.random_seed = seed_bytes(seed);
    let mut versus = Versus::new(&res);
    let mut log = GameLog::new(max_ticks);

    for (i, player) in players.iter_mut().enumerate() {
        player.send(&format!("GAME_START {i} {seed}\n"));
    }

    let start = Instant::now();
    let mut winner = None;

    for tick in 0..max_ticks {
        let deadline = start + TICK * (tick as u32 + 1);
        std::thread::sleep(deadline.saturating_duration_since(Instant::now())); // plain nanosleep
        log.woke(start.elapsed());

        let actions = [0, 1].map(|i| players[i].take_input().unwrap_or(Action::E));

        match (players[0].gone, players[1].gone) {
            (true, true) => break,
            (true, false) => {
                winner = Some(1);
                break;
            }
            (false, true) => {
                winner = Some(0);
                break;
            }
            (false, false) => {}
        }

        versus.tick(actions);
        log.applied(actions);

        let frame = format!("FRAME {tick} {:?} {:?}\n", actions[0], actions[1]);
        for player in &mut players {
            player.send(&frame);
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

    log.write(
        &game_id.to_string_lossy(),
        seed,
        dir(trace_dir).as_deref(),
        dir(stats_dir).as_deref(),
    );

    let code = winner.map_or("D".to_string(), |w| w.to_string());
    let mut stdout = io::stdout();
    writeln!(stdout, "RESULT {code}")?;
    stdout.flush()?;

    for (i, player) in players.iter_mut().enumerate() {
        player.send(&format!("GAMEOVER {}\n", common::result_for(winner, i)));
    }
    close_gracefully(&mut players);
    Ok(())
}

fn close_gracefully(players: &mut [Player; 2]) {
    for p in players.iter() {
        let _ = p.stream.shutdown(Shutdown::Write);
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    while players.iter().any(|p| !p.gone) && Instant::now() < deadline {
        for p in players.iter_mut().filter(|p| !p.gone) {
            p.take_input();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}