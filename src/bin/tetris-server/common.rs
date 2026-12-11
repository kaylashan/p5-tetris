
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clap::{Parser, ValueEnum};
use p5_tetris::input::{Action, parse};

pub const TICK: Duration = Duration::from_nanos(16_666_667);

#[derive(Clone, Copy, ValueEnum)]
pub enum Mode {
    MultiProcess,
    Threads,
    Async,
}

#[derive(Parser, Clone)]
#[command(name = "tetris-server")]
pub struct Config {
    #[arg(long, default_value = "resources")]
    pub resources: PathBuf,
    #[arg(long, default_value_t = 8080)]
    pub port: u16,
    #[arg(long, value_enum, default_value = "threads")]
    pub mode: Mode,
    #[arg(long)]
    pub trace_dir: Option<PathBuf>,
    #[arg(long, default_value_t = 18000)]
    pub max_game_ticks: usize,
    #[arg(long)]
    pub tick_stats: Option<PathBuf>,
    #[arg(long, default_value = "leaderboard.txt")]
    pub leaderboard_file: PathBuf,
}

pub fn raise_fd_limit() {
    unsafe {
        let mut lim: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) == 0 {
            lim.rlim_cur = lim.rlim_max;
            libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
        }
    }
}

pub fn run_id() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("{secs}-{}", std::process::id())
}

pub fn parse_input(line: &str) -> Option<Action> {
    let mut parts = line.split_whitespace();
    match (parts.next(), parts.next(), parts.next()) {
        (Some("INPUT"), Some(a), None) if a.len() == 1 => parse(a).ok()?.first().copied(),
        _ => None,
    }
}

pub fn result_for(winner: Option<usize>, player: usize) -> &'static str {
    match winner {
        Some(w) if w == player => "WIN",
        Some(_) => "LOSS",
        None => "DRAW",
    }
}

// Leaderboard
struct BotStats {
    elo: f64,
    wins: u64,
    losses: u64,
    draws: u64,
}

#[derive(Default)]
pub struct Leaderboard {
    bots: HashMap<String, BotStats>,
    dirty: bool,
}

impl Leaderboard {
    pub fn load(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut board = Self::default();
        for line in text.lines() {
            let bad = || io::Error::other(format!("bad leaderboard line: {line}"));
            let f: Vec<&str> = line.split(' ').collect();
            let [name, elo, wins, losses, draws] = f[..] else {
                return Err(bad());
            };
            let stats = BotStats {
                elo: elo.parse().map_err(|_| bad())?,
                wins: wins.parse().map_err(|_| bad())?,
                losses: losses.parse().map_err(|_| bad())?,
                draws: draws.parse().map_err(|_| bad())?,
            };
            board.bots.insert(name.to_string(), stats);
        }
        Ok(board)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.bots.contains_key(name)
    }

    pub fn register(&mut self, name: &str) -> bool {
        let valid = (1..=32).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_graphic());
        if !valid || self.contains(name) {
            return false;
        }
        let stats = BotStats { elo: 1000.0, wins: 0, losses: 0, draws: 0 };
        self.bots.insert(name.to_string(), stats);
        self.dirty = true;
        true
    }

    pub fn record(&mut self, players: &[String; 2], winner: Option<usize>) {
        let (Some(a), Some(b)) = (self.bots.get(&players[0]), self.bots.get(&players[1])) else {
            return;
        };
        let expected0 = 1.0 / (1.0 + 10.0_f64.powf((b.elo - a.elo) / 400.0));
        let expected = [expected0, 1.0 - expected0];
        for i in 0..2 {
            let bot = self.bots.get_mut(&players[i]).expect("checked above");
            let score = match winner {
                Some(w) if w == i => {
                    bot.wins += 1;
                    1.0
                }
                Some(_) => {
                    bot.losses += 1;
                    0.0
                }
                None => {
                    bot.draws += 1;
                    0.5
                }
            };
            bot.elo += 32.0 * (score - expected[i]);
        }
        self.dirty = true;
    }

    pub fn render(&self) -> String {
        let mut bots: Vec<_> = self.bots.iter().collect();
        bots.sort_by(|a, b| {
            b.1.elo
                .round()
                .total_cmp(&a.1.elo.round())
                .then_with(|| a.0.cmp(b.0))
        });
        let mut out = format!("LEADERBOARD {}\n", bots.len());
        for (i, (name, s)) in bots.iter().enumerate() {
            out.push_str(&format!(
                "{} {} {:.3} {} {} {}\n",
                i + 1, name, s.elo, s.wins, s.losses, s.draws
            ));
        }
        out
    }

    pub fn snapshot(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let mut out = String::new();
        for (name, s) in &self.bots {
            out.push_str(&format!(
                "{name} {} {} {} {}\n",
                s.elo, s.wins, s.losses, s.draws
            ));
        }
        Some(out)
    }
    pub fn elo(&self, name: &str) -> Option<f64> {
        self.bots.get(name).map(|b| b.elo)
    }
}

pub fn save(path: &Path, contents: &str) {
    let tmp = path.with_extension("tmp");
    if let Err(e) = fs::write(&tmp, contents).and_then(|()| fs::rename(&tmp, path)) {
        eprintln!("failed to save leaderboard: {e}");
    }
}

// Game logs

pub struct GameLog {
    trace: [String; 2],
    tick_us: Vec<u64>,
}

impl GameLog {
    pub fn new(max_ticks: usize) -> Self {
        Self {
            trace: [String::with_capacity(max_ticks), String::with_capacity(max_ticks)],
            tick_us: Vec::with_capacity(max_ticks),
        }
    }

    pub fn woke(&mut self, since_start: Duration) {
        self.tick_us.push(since_start.as_micros() as u64);
    }

    pub fn applied(&mut self, actions: [Action; 2]) {
        for i in 0..2 {
            self.trace[i].push_str(&format!("{:?}", actions[i]));
        }
    }

    pub fn write(&self, id: &str, seed: u64, trace_dir: Option<&Path>, stats_dir: Option<&Path>) {
        let file = format!("{id}.txt");
        if let Some(dir) = trace_dir {
            //let text = format!("{}\n{}\n", self.trace[0], self.trace[1]);
            let text = format!("{seed}\n{}\n{}\n", self.trace[0], self.trace[1]);
            if let Err(e) = fs::write(dir.join(&file), text) {
                eprintln!("failed to write trace: {e}");
            }
        }
        if let Some(dir) = stats_dir {
            let result = (|| -> io::Result<()> {
                let mut out = io::BufWriter::new(fs::File::create(dir.join(&file))?);
                let t0 = self.tick_us.first().copied().unwrap_or(0) as i64;
                for k in 1..self.tick_us.len() {
                    let t = self.tick_us[k] as i64;
                    let interval = t - self.tick_us[k - 1] as i64;
                    let lateness = t - (t0 + (k as i64 * 1_000_000) / 60);
                    writeln!(out, "{k} {interval} {lateness}")?;
                }
                out.flush()
            })();
            if let Err(e) = result {
                eprintln!("failed to write tick stats: {e}");
            }
        }
    }
}
// Elo-based matchmaking

pub fn elo_tolerance(wait: Duration) -> f64 {
    let seconds = wait.as_secs_f64();

    if seconds >= 30.0 {
        f64::INFINITY
    } else {
        100.0 + 20.0 * seconds
    }
}

pub fn match_quality(elo0: f64, elo1: f64) -> f64 {
    let p = 1.0 / (1.0 + 10.0_f64.powf((elo1 - elo0) / 400.0));
    4.0 * p * (1.0 - p)
}

pub fn log_match(game_id: u64, names: [&str; 2], waits: [Duration; 2], elos: [f64; 2]) {
    println!(
        "MATCH_STATS {} {} {} {:.3} {:.3} {:.2} {:.2} {:.4}",
        game_id, names[0], names[1],
        waits[0].as_secs_f64(), waits[1].as_secs_f64(),
        elos[0], elos[1], match_quality(elos[0], elos[1])
    );
}

pub fn choose_match(
    players: &[(f64, Duration)],
) -> Option<(usize, usize)> {
    for i in 0..players.len() {
        let mut best = None;
        let mut best_gap = f64::INFINITY;

        for j in (i + 1)..players.len() {
            let (elo0, wait0) = players[i];
            let (elo1, wait1) = players[j];

            let gap = (elo0 - elo1).abs();
            let tolerance = elo_tolerance(wait0.max(wait1));

            if gap <= tolerance && gap < best_gap {
                best = Some(j);
                best_gap = gap;
            }
        }

        if let Some(j) = best {
            return Some((i, j));
        }
    }

    None
}

