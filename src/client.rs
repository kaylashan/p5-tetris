use crate::bot::{MultiPlayerBot, TetrisAction};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc;
use std::thread; // tetris action??

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameResult {
    Win,
    Loss,
    Draw,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

#[derive(Debug)]
<<<<<<< HEAD
pub struct LeaderboardRow{ 
    pub username: String,
    pub rank: u32, 
    pub elo: f64, 
    pub wins: u64, 
    pub losses: u64, 
=======
pub struct LeaderboardRow {
    pub rank: u32,
    pub elo: f64,
    pub wins: u64,
    pub losses: u64,
>>>>>>> ec50c50 (Implement  initial multithreaded server)
    pub draws: u64,
}

pub type Leaderboard = Vec<LeaderboardRow>;

fn send_input(w: &mut TcpStream, a: TetrisAction) -> io::Result<()> {
    w.write_all(format!("INPUT {}\n", a.to_char()).as_bytes())
}

// Connection to server
pub struct Client {
    username: Option<String>,
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

fn read_line(r: &mut BufReader<TcpStream>) -> io::Result<String> {
    let mut s = String::new();
    if r.read_line(&mut s)? == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "server closed connection",
        ));
    }
    Ok(s.trim_end_matches(&['\r', '\n'][..]).to_string())
}

impl Client {
    // Some connection logic here
    pub fn connect(addr: &str) -> io::Result<Self> {
        let stream = TcpStream::connect(addr)?;
        stream.set_nodelay(true)?;
        let writer = stream.try_clone()?;
        Ok(Self {
            username: None,
            reader: BufReader::new(stream),
            writer,
        })
    }

    fn send(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(format!("{line}\n").as_bytes())
    }

    pub fn register(addr: &str, username: &str) -> io::Result<Self> {
        let mut res = Self::connect(addr)?;
        res.send(&format!("REGISTER {username}"))?;
        match read_line(&mut res.reader)?.as_str() {
            "OK" => {
                res.username = Some(username.to_string());
                return Ok(res);
            }
            _ => return Err(bad(format!("Register failed"))),
        }
    }

    pub fn with_username(mut self, username: &str) -> Self {
        self.username = Some(username.into());
        self
    }

    pub fn matchmake(&mut self) -> io::Result<GameConnection> {
        let name = self
            .username
            .clone()
            .ok_or_else(|| bad("no username set"))?;
        self.send(&format!("MATCHMAKE {name}"))?;
        loop {
            let line = read_line(&mut self.reader)?;
            let mut it = line.split_whitespace();
            match it.next() {
                Some("QUEUING") | Some("QUEUEING") => continue,
                Some("GAME_START") => {
                    let player: usize = it
                        .next()
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(|| bad(&line))?;
                    let seed: u64 = it
                        .next()
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(|| bad(&line))?;
                    if player > 1 {
                        return Err(bad(format!("bad player id: {line}")));
                    }
                    return Ok(GameConnection {
                        client: self,
                        player,
                        seed,
                    });
                }
                _ => return Err(bad(format!("matchmake failed: {line}"))),
            }
        }
    }

    pub fn leaderboard(&mut self) -> io::Result<Leaderboard> {
        self.send("LEADERBOARD")?;
        let head = read_line(&mut self.reader)?;
        let n: usize = head
            .strip_prefix("LEADERBOARD ")
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| bad(format!("bad leaderboard header: {head}")))?;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            let line = read_line(&mut self.reader)?;

            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() < 6 { return Err(bad(format!("bad leaderboard row: {line}"))); }
            let n = toks.len();
            let p = |s: &str| s.parse::<f64>().map_err(|_| bad(format!("bad number in row: {line}")));
            rows.push(LeaderboardRow {
                rank: p(toks[0])? as u32,
                username: toks[1..n - 4].join(" "),
                elo: p(toks[n - 4])?,
                wins: p(toks[n - 3])? as u64,
                losses: p(toks[n - 2])? as u64,
                draws: p(toks[n - 1])? as u64,
            });
            /*
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.len() < 5 {
                return Err(bad(format!("bad leaderboard row: {line}")));
            }
            // let t = &t[t.len() - 5..];
            let p = |s: &str| {
                s.parse::<f64>()
                    .map_err(|_| bad(format!("bad number in: {line}")))
            };
            // rows.push(LeaderboardRow {
            //     rank: p(t[0])? as u32,
            //     elo: p(t[1])?,
            //     wins: p(t[2])? as u64,
            //     losses: p(t[3])? as u64,
            //     draws: p(t[4])? as u64,
            // });
            let offset = if t.len() == 6 { 1 } else { 0 };
            rows.push(LeaderboardRow {
<<<<<<< HEAD
                rank: p(t[0])? as u32, elo: p(t[1])?,
                wins: p(t[2])? as u64, losses: p(t[3])? as u64, draws: p(t[4])? as u64,
            }); */
=======
                rank: p(t[0])? as u32,
                elo: p(t[1 + offset])?,
                wins: p(t[2 + offset])? as u64,
                losses: p(t[3 + offset])? as u64,
                draws: p(t[4 + offset])? as u64,
            });
>>>>>>> ec50c50 (Implement  initial multithreaded server)
        }
        Ok(rows)
    }
}

enum Msg {
    Frame { p0: char, p1: char },
    Over(GameResult),
}

fn parse_msg(line: &str) -> io::Result<Msg> {
    let mut it = line.split_whitespace();
    match it.next() {
        Some("FRAME") => {
            let _tick = it.next();
            let c = |o: Option<&str>| o.and_then(|s| s.chars().next()).ok_or_else(|| bad(line));
            Ok(Msg::Frame {
                p0: c(it.next())?,
                p1: c(it.next())?,
            })
        }
        Some("GAMEOVER") | Some("GAME_OVER") => Ok(Msg::Over(match it.next() {
            Some("WIN") => GameResult::Win,
            Some("LOSS") | Some("LOSE") => GameResult::Loss,
            Some("DRAW") | Some("TIE") => GameResult::Draw,
            _ => return Err(bad(line)),
        })),
        _ => Err(bad(format!("unexpected message: {line}"))),
    }
}

pub struct GameConnection<'a> {
    client: &'a mut Client,
    pub player: usize,
    pub seed: u64,
}
impl<'a> GameConnection<'a> {
    pub fn play<B, F>(self, make_bot: F) -> io::Result<GameResult>
    where
        B: MultiPlayerBot,
        F: FnOnce(usize, u64) -> B,
    {
        let player = self.player;
        let seed = self.seed;
        let Client { reader, writer, .. } = self.client;
        let mut bot = make_bot(player, seed);

        thread::scope(|s| {
            let (tx, rx) = mpsc::channel::<io::Result<Msg>>();
            s.spawn(move || {
                loop {
                    let msg = read_line(reader).and_then(|l| parse_msg(&l));
                    let done = !matches!(msg, Ok(Msg::Frame { .. }));
                    if tx.send(msg).is_err() || done {
                        break;
                    }
                }
            });

            let run = (|| -> io::Result<GameResult> {
                send_input(writer, bot.get_move())?;

                loop {
                    let mut batch = vec![rx.recv().map_err(|_| bad("reader thread died"))?];
                    while let Ok(m) = rx.try_recv() {
                        batch.push(m);
                    }

                    for m in batch {
                        match m? {
                            Msg::Frame { p0, p1 } => {
                                let a0 = TetrisAction::from_char(p0)
                                    .ok_or_else(|| bad("bad action in FRAME"))?;
                                let a1 = TetrisAction::from_char(p1)
                                    .ok_or_else(|| bad("bad action in FRAME"))?;
                                let acts = if player == 0 { [a0, a1] } else { [a1, a0] };
                                bot.update_with(&acts);
                            }
                            Msg::Over(r) => return Ok(r),
                        }
                    }

                    send_input(writer, bot.get_move())?;
                }
            })();

            if run.is_err() {
                let _ = writer.shutdown(Shutdown::Both);
            }
            run
        })
    }
}
