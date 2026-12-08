use std::path::Path;
use std::time::Instant;

use crate::bot::{BadBot, GoodBot, MultiPlayerBot, TetrisAction};
use crate::input::Action;
use crate::resources::Resources;
use crate::versus::Versus;

const MAX_FRAMES: usize = 200_000;

const FRAME_BUDGET_SECS: f64 = 1.0 / 60.0;

pub trait DynBot {
    fn next_action(&self) -> TetrisAction;
    fn observe(&mut self, p_actions: &[TetrisAction]);
}

impl<B: MultiPlayerBot> DynBot for B {
    fn next_action(&self) -> TetrisAction {
        MultiPlayerBot::get_move(self)
    }
    fn observe(&mut self, p_actions: &[TetrisAction]) {
        MultiPlayerBot::update_with(self, p_actions)
    }
}

pub const BOT_NAMES: [&str; 2] = ["good-bot", "bad-bot"];

pub fn make_bot(name: &str, resources_dir: &Path) -> Option<Box<dyn DynBot>> {
    match name {
        "good-bot" => Some(Box::new(GoodBot::new(resources_dir))),
        "bad-bot" => Some(Box::new(BadBot::new(resources_dir))),
        _ => None,
    }
}

fn action_char(a: TetrisAction) -> char {
    match a {
        TetrisAction::C => 'C',
        TetrisAction::W => 'W',
        TetrisAction::L => 'L',
        TetrisAction::R => 'R',
        TetrisAction::D => 'D',
        TetrisAction::H => 'H',
        TetrisAction::E => 'E',
    }
}

pub struct MatchResult {
    pub board: String,
    pub traces: [String; 2],
    pub topped: [bool; 2],
    pub frames: usize,
    pub max_frame_secs: f64,
}

pub fn run_match(res: &Resources, mut bots: [Box<dyn DynBot>; 2]) -> MatchResult {
    let mut v = Versus::new(res);
    let mut traces = [String::new(), String::new()];
    let mut frames = 0;
    let mut max_frame_secs = 0.0f64;

    while !v.over() && frames < MAX_FRAMES {
        let t = Instant::now();
        let a0 = bots[0].next_action();
        let mut cost0 = t.elapsed().as_secs_f64();

        let t = Instant::now();
        let a1 = bots[1].next_action();
        let mut cost1 = t.elapsed().as_secs_f64();

        traces[0].push(action_char(a0));
        traces[1].push(action_char(a1));
        v.tick([Action::from(a0), Action::from(a1)]);

        // each bot sees itself as index 0
        let t = Instant::now();
        bots[0].observe(&[a0, a1]);
        cost0 += t.elapsed().as_secs_f64();

        let t = Instant::now();
        bots[1].observe(&[a1, a0]);
        cost1 += t.elapsed().as_secs_f64();

        max_frame_secs = max_frame_secs.max(cost0).max(cost1);
        frames += 1;
    }

    MatchResult {
        board: v.serialize(),
        traces,
        topped: [v.games[0].is_topped_out(), v.games[1].is_topped_out()],
        frames,
        max_frame_secs,
    }
}

// --trace-bot-run --p1 <bot1> --o1 <trace1> --p2 <bot2> --o2 <trace2>
pub fn trace_bot_run(
    res: &Resources,
    resources_dir: &Path,
    bot1: &str,
    trace1: &Path,
    bot2: &str,
    trace2: &Path,
) -> Result<String, String> {
    let b1 = make_bot(bot1, resources_dir).ok_or_else(|| format!("unknown bot: {bot1}"))?;
    let b2 = make_bot(bot2, resources_dir).ok_or_else(|| format!("unknown bot: {bot2}"))?;

    let r = run_match(res, [b1, b2]);

    std::fs::write(trace1, &r.traces[0]).map_err(|e| format!("{}: {e}", trace1.display()))?;
    std::fs::write(trace2, &r.traces[1]).map_err(|e| format!("{}: {e}", trace2.display()))?;

    if r.max_frame_secs > FRAME_BUDGET_SECS {
        eprintln!(
            "warning: slowest frame took {:.1} ms (budget {:.1} ms)",
            r.max_frame_secs * 1000.0,
            FRAME_BUDGET_SECS * 1000.0
        );
    }
    if r.frames >= MAX_FRAMES {
        eprintln!("warning: hit the {MAX_FRAMES}-frame cap before anyone topped out");
    }
    Ok(r.board)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input;
    use crate::versus::simulate_multi;
    use std::path::PathBuf;

    fn dir() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/resources"))
    }

    fn res() -> Resources {
        Resources::load(&dir()).unwrap()
    }

    struct Always(TetrisAction);
    impl DynBot for Always {
        fn next_action(&self) -> TetrisAction {
            self.0
        }
        fn observe(&mut self, _: &[TetrisAction]) {}
    }

    fn replay(res: &Resources, r: &MatchResult) -> String {
        let p1 = input::parse(&r.traces[0]).unwrap();
        let p2 = input::parse(&r.traces[1]).unwrap();
        simulate_multi(res, &[p1, p2])
    }

    #[test]
    fn replay_matches_harness_with_trivial_bots() {
        let res = res();
        let bots: [Box<dyn DynBot>; 2] = [
            Box::new(Always(TetrisAction::H)),
            Box::new(Always(TetrisAction::H)),
        ];
        let r = run_match(&res, bots);
        assert!(r.topped[0] || r.topped[1]);
        assert_eq!(replay(&res, &r), r.board);
    }

    #[test]
    fn good_bot_beats_bad_bot_and_replays() {
        let res = res();
        let d = dir();
        let bots = [
            make_bot("good-bot", &d).unwrap(),
            make_bot("bad-bot", &d).unwrap(),
        ];
        let r = run_match(&res, bots);
        assert!(!r.topped[0], "good-bot topped out");
        assert!(r.topped[1], "bad-bot never topped out");
        assert_eq!(replay(&res, &r), r.board);
    }

    #[test]
    fn every_listed_bot_exists() {
        let d = dir();
        for name in BOT_NAMES {
            assert!(
                make_bot(name, &d).is_some(),
                "{name} is listed but not registered"
            );
        }
    }
}

/*

use std::path::Path;
use std::time::Instant;

use crate::bot::{BadBot, GoodBot};
use crate::bot::{BoardState, GarbageLine, MultiPlayerBot, TetrisAction};
use crate::input::Action;
use crate::resources::Resources;
use crate::versus::Versus;

const MAX_FRAMES: usize = 200_000;
const FRAME_BUDGET_SECS: f64 = 1.0 / 60.0;

pub type BotFn =
    Box<dyn FnMut(&BoardState, &[GarbageLine], &BoardState, &[GarbageLine]) -> TetrisAction>;

pub const BOT_NAMES: [&str; 2] = ["good-bot", "bad-bot"];

fn wrap<B: MultiPlayerBot + 'static>() -> BotFn {
    let mut bot = B::new(std::path::Path::new("resources"));
    Box::new(move |_p1, _g1, _p2, _g2| bot.get_move())
}

pub fn make_bot(name: &str) -> Option<BotFn> {
    match name {
        "good-bot" => Some(wrap::<GoodBot>()),
        "bad-bot" => Some(wrap::<BadBot>()),
        _ => None,
    }
}

fn action_char(a: TetrisAction) -> char {
    match a {
        TetrisAction::C => 'C',
        TetrisAction::W => 'W',
        TetrisAction::L => 'L',
        TetrisAction::R => 'R',
        TetrisAction::D => 'D',
        TetrisAction::H => 'H',
        TetrisAction::E => 'E',
    }
}

pub struct MatchResult {
    pub board: String,
    pub traces: [String; 2],
    pub topped: [bool; 2],
    pub frames: usize,
    pub max_move_secs: f64,
}

pub fn run_match(res: &Resources, mut bots: [BotFn; 2]) -> MatchResult {
    let mut v = Versus::new(res);
    let mut traces = [String::new(), String::new()];
    let mut frames = 0;
    let mut max_move_secs = 0.0f64;

    while !v.over() && frames < MAX_FRAMES {
        let states = v.board_states();
        let garbage = [v.garbage_lines(0), v.garbage_lines(1)];

        let t = Instant::now();
        let a0 = (bots[0])(
            &states[0],
            garbage[0].as_slice(),
            &states[1],
            garbage[1].as_slice(),
        );
        let d0 = t.elapsed().as_secs_f64();

        let t = Instant::now();
        let a1 = (bots[1])(
            &states[1],
            garbage[1].as_slice(),
            &states[0],
            garbage[0].as_slice(),
        );
        let d1 = t.elapsed().as_secs_f64();

        max_move_secs = max_move_secs.max(d0).max(d1);

        traces[0].push(action_char(a0));
        traces[1].push(action_char(a1));
        v.tick([Action::from(a0), Action::from(a1)]);
        frames += 1;
    }

    MatchResult {
        board: v.serialize(),
        traces,
        topped: [v.games[0].is_topped_out(), v.games[1].is_topped_out()],
        frames,
        max_move_secs,
    }
}

pub fn trace_bot_run(
    res: &Resources,
    bot1: &str,
    trace1: &Path,
    bot2: &str,
    trace2: &Path,
) -> Result<String, String> {
    let b1 = make_bot(bot1).ok_or_else(|| format!("unknown bot: {bot1}"))?;
    let b2 = make_bot(bot2).ok_or_else(|| format!("unknown bot: {bot2}"))?;

    let r = run_match(res, [b1, b2]);

    std::fs::write(trace1, &r.traces[0]).map_err(|e| format!("{}: {e}", trace1.display()))?;
    std::fs::write(trace2, &r.traces[1]).map_err(|e| format!("{}: {e}", trace2.display()))?;

    if r.max_move_secs > FRAME_BUDGET_SECS {
        eprintln!(
            "warning: slowest get_move took {:.1} ms (budget {:.1} ms)",
            r.max_move_secs * 1000.0,
            FRAME_BUDGET_SECS * 1000.0
        );
    }
    if r.frames >= MAX_FRAMES {
        eprintln!("warning: hit the {MAX_FRAMES}-frame cap before anyone topped out");
    }
    Ok(r.board)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input;
    use crate::versus::simulate_multi;

    fn res() -> Resources {
        Resources::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/resources"))).unwrap()
    }

    fn always(a: TetrisAction) -> BotFn {
        Box::new(move |_, _, _, _| a)
    }

    fn replay(res: &Resources, r: &MatchResult) -> String {
        let p1 = input::parse(&r.traces[0]).unwrap();
        let p2 = input::parse(&r.traces[1]).unwrap();
        simulate_multi(res, &[p1, p2])
    }

    #[test]
    fn replay_matches_harness_with_trivial_bots() {
        let res = res();
        let r = run_match(&res, [always(TetrisAction::H), always(TetrisAction::H)]);
        assert!(r.topped[0] || r.topped[1]);
        assert_eq!(replay(&res, &r), r.board);
    }

    #[test]
    fn good_bot_beats_bad_bot_and_replays() {
        let res = res();
        let r = run_match(
            &res,
            [make_bot("good-bot").unwrap(), make_bot("bad-bot").unwrap()],
        );
        assert!(!r.topped[0], "good-bot topped out");
        assert!(r.topped[1], "bad-bot never topped out");
        assert_eq!(replay(&res, &r), r.board);
    }

    #[test]
    fn every_listed_bot_exists() {
        for name in BOT_NAMES {
            assert!(
                make_bot(name).is_some(),
                "{name} is listed but not registered"
            );
        }
    }
}
*/
