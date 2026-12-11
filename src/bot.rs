use crate::versus::Versus;
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TetrominoType {
    I,
    J,
    L,
    O,
    S,
    Z,
    T,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TetrisAction {
    C,
    W,
    L,
    R,
    D,
    H,
    E,
}

impl TetrisAction {
    pub fn to_char(self) -> char {
        match self {
            Self::C => 'C',
            Self::W => 'W',
            Self::L => 'L',
            Self::R => 'R',
            Self::D => 'D',
            Self::H => 'H',
            Self::E => 'E',
        }
    }
    pub fn from_char(c: char) -> Option<Self> {
        Some(match c {
            'C' => Self::C,
            'W' => Self::W,
            'L' => Self::L,
            'R' => Self::R,
            'D' => Self::D,
            'H' => Self::H,
            'E' => Self::E,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CellState {
    Filled,
    Empty,
}

pub struct BoardState {
    pub tetromino_row: usize,
    pub tetromino_col: usize,
    pub tetromino_rotation: usize,
    pub tetromino: TetrominoType,
    pub board: [[CellState; 10]; 20],
}

pub trait SinglePlayerBot {
    /// Create a new bot given the path to the resources dir.
    fn new(config: &Path) -> Self;

    /// Gets an action to perform based on the board state. This should be called
    /// every frame.
    fn get_move(&self) -> TetrisAction;

    /// Updates the current bot state assuming the player plays a given action.
    /// If the bot is playing, this will likely be the result of
    /// `bot.get_move()`.
    fn update_with(&mut self, action: TetrisAction);
}

// (x, y, rotation)
type Pos = (i32, i32, usize);

pub struct MyBot {
    plan: VecDeque<TetrisAction>,
    game: crate::game::Game,
}

impl MyBot {
    // from tetrominoes.json
    fn shape(t: TetrominoType, r: usize) -> [(i32, i32); 4] {
        use TetrominoType::*;

        let states: [[(i32, i32); 4]; 4] = match t {
            I => [
                [(-1, 0), (0, 0), (1, 0), (2, 0)],
                [(0, 1), (0, 0), (0, -1), (0, -2)],
                [(-2, 0), (-1, 0), (0, 0), (1, 0)],
                [(0, 2), (0, 1), (0, 0), (0, -1)],
            ],
            J => [
                [(-1, 1), (-1, 0), (0, 0), (1, 0)],
                [(0, 1), (1, 1), (0, 0), (0, -1)],
                [(-1, 0), (0, 0), (1, 0), (1, -1)],
                [(0, 1), (0, 0), (0, -1), (-1, -1)],
            ],
            L => [
                [(-1, 0), (0, 0), (1, 0), (1, 1)],
                [(0, 1), (0, 0), (0, -1), (1, -1)],
                [(-1, 0), (0, 0), (1, 0), (-1, -1)],
                [(-1, 1), (0, 1), (0, 0), (0, -1)],
            ],
            O => [
                [(0, 1), (1, 1), (0, 0), (1, 0)],
                [(0, 0), (1, 0), (0, -1), (1, -1)],
                [(-1, 0), (0, 0), (-1, -1), (0, -1)],
                [(-1, 1), (0, 1), (-1, 0), (0, 0)],
            ],
            S => [
                [(0, 1), (1, 1), (-1, 0), (0, 0)],
                [(0, 1), (0, 0), (1, 0), (1, -1)],
                [(0, 0), (1, 0), (-1, -1), (0, -1)],
                [(-1, 1), (-1, 0), (0, 0), (0, -1)],
            ],
            Z => [
                [(-1, 1), (0, 1), (0, 0), (1, 0)],
                [(1, 1), (0, 0), (1, 0), (0, -1)],
                [(-1, 0), (0, 0), (0, -1), (1, -1)],
                [(0, 1), (-1, 0), (0, 0), (-1, -1)],
            ],
            T => [
                [(0, 0), (0, 1), (-1, 0), (1, 0)],
                [(0, 0), (0, 1), (1, 0), (0, -1)],
                [(-1, 0), (0, 0), (0, -1), (1, 0)],
                [(-1, 0), (0, 0), (0, 1), (0, -1)],
            ],
        };

        states[r % 4]
    }

    // Match the board's collision rules for visible rows
    fn valid(board: &[[CellState; 10]; 20], t: TetrominoType, (x, y, r): Pos) -> bool {
        Self::shape(t, r).iter().all(|&(dx, dy)| {
            let cx = x + dx;
            let cy = y + dy;

            cx >= 0
                && cx < 10
                && cy >= 0
                && (cy >= 20 || matches!(board[cy as usize][cx as usize], CellState::Empty))
        })
    }

    // Simulate the wall-kick tables from wall_kicks.json
    fn rotate(
        board: &[[CellState; 10]; 20],
        t: TetrominoType,
        pos: Pos,
        clockwise: bool,
    ) -> Option<Pos> {
        let new_rot = if clockwise {
            (pos.2 + 1) % 4
        } else {
            (pos.2 + 3) % 4
        };

        let normal: [[(i32, i32); 5]; 4] = [
            [(0, 0), (0, 0), (0, 0), (0, 0), (0, 0)],
            [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
            [(0, 0), (0, 0), (0, 0), (0, 0), (0, 0)],
            [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
        ];

        let i_kicks: [[(i32, i32); 5]; 4] = [
            [(0, 0), (-1, 0), (2, 0), (-1, 0), (2, 0)],
            [(-1, 0), (0, 0), (0, 0), (0, 1), (0, -2)],
            [(-1, 1), (1, 1), (-2, 1), (1, 0), (-2, 0)],
            [(0, 1), (0, 1), (0, 1), (0, -1), (0, 2)],
        ];

        let o_kicks: [[(i32, i32); 1]; 4] = [[(0, 0)], [(0, -1)], [(-1, -1)], [(-1, 0)]];

        if t == TetrominoType::O {
            let from = o_kicks[pos.2][0];
            let to = o_kicks[new_rot][0];

            let next = (pos.0 + from.0 - to.0, pos.1 + from.1 - to.1, new_rot);

            return Self::valid(board, t, next).then_some(next);
        }

        let table = if t == TetrominoType::I {
            &i_kicks
        } else {
            &normal
        };

        for i in 0..5 {
            let from = table[pos.2][i];
            let to = table[new_rot][i];

            let next = (pos.0 + from.0 - to.0, pos.1 + from.1 - to.1, new_rot);

            if Self::valid(board, t, next) {
                return Some(next);
            }
        }

        None
    }

    // Lower scores are better
    fn score(board: &[[bool; 10]; 20], lines: usize) -> f64 {
        let mut heights = [0usize; 10];
        let mut holes = 0usize;

        for x in 0..10 {
            let mut seen = false;

            for y in (0..20).rev() {
                if board[y][x] {
                    if !seen {
                        heights[x] = y + 1;
                        seen = true;
                    }
                } else if seen {
                    holes += 1;
                }
            }
        }

        let height: usize = heights.iter().sum();

        let bump: usize = heights.windows(2).map(|w| w[0].abs_diff(w[1])).sum();

        0.5 * height as f64 + 0.35 * bump as f64 + 8.0 * holes as f64 - 10.0 * lines as f64
    }

    // Simulate locking a piece, clearing rows, and scoring
    fn evaluate(state: &BoardState, pos: Pos) -> Option<f64> {
        let mut board = [[false; 10]; 20];

        for y in 0..20 {
            for x in 0..10 {
                board[y][x] = matches!(state.board[y][x], CellState::Filled);
            }
        }

        for (dx, dy) in Self::shape(state.tetromino, pos.2) {
            let x = pos.0 + dx;
            let y = pos.1 + dy;

            if !(0..10).contains(&x) || !(0..20).contains(&y) {
                return None;
            }

            board[y as usize][x as usize] = true;
        }

        let mut kept: Vec<[bool; 10]> = board
            .iter()
            .filter(|row| !row.iter().all(|&c| c))
            .copied()
            .collect();

        let lines = 20 - kept.len();

        kept.resize(20, [false; 10]);

        for (y, row) in kept.into_iter().enumerate() {
            board[y] = row;
        }

        Some(Self::score(&board, lines))
    }

    // Breadth-first search over reachable piece positions
    fn search(state: &BoardState) -> VecDeque<TetrisAction> {
        let start: Pos = (
            state.tetromino_col as i32,
            state.tetromino_row as i32,
            state.tetromino_rotation % 4,
        );

        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();

        queue.push_back((start, Vec::<TetrisAction>::new()));
        visited.insert(start);

        let mut best_score = f64::INFINITY;
        let mut best_plan = vec![TetrisAction::H];

        while let Some((pos, path)) = queue.pop_front() {
            // Predict landing after a hard drop.
            let mut landing = pos;

            while Self::valid(
                &state.board,
                state.tetromino,
                (landing.0, landing.1 - 1, landing.2),
            ) {
                landing.1 -= 1;
            }

            if let Some(score) = Self::evaluate(state, landing) {
                if score < best_score {
                    best_score = score;
                    best_plan = path.clone();
                    best_plan.push(TetrisAction::H);
                }
            }

            // Explore left, right, clockwise, counterclockwise
            let moves = [
                (TetrisAction::L, Some((pos.0 - 1, pos.1, pos.2))),
                (TetrisAction::R, Some((pos.0 + 1, pos.1, pos.2))),
                (
                    TetrisAction::C,
                    Self::rotate(&state.board, state.tetromino, pos, true),
                ),
                (
                    TetrisAction::W,
                    Self::rotate(&state.board, state.tetromino, pos, false),
                ),
            ];

            for (action, next) in moves {
                if let Some(next) = next {
                    if Self::valid(&state.board, state.tetromino, next) && visited.insert(next) {
                        let mut next_path = path.clone();
                        next_path.push(action);
                        queue.push_back((next, next_path));
                    }
                }
            }
        }

        if best_score == f64::INFINITY {
            eprintln!(
                "WARNING: No valid placement found for {:?}",
                state.tetromino
            );
        }

        best_plan.into()
    }
}

impl SinglePlayerBot for MyBot {
    fn new(config: &Path) -> Self {
        let res =
            crate::resources::Resources::load(config).expect("Failed to load Tetris resources");
        let game = crate::game::Game::new(res);
        let plan = Self::search(&game.board_state());

        Self { plan, game }
    }

    fn get_move(&self) -> TetrisAction {
        self.plan.front().copied().unwrap_or(TetrisAction::H)
    }

    fn update_with(&mut self, action: TetrisAction) {
        self.game.step(action.into());

        if self.plan.front().copied() == Some(action) {
            self.plan.pop_front();
        } else {
            self.plan.clear();
        }
        if !self.game.is_topped_out() && (self.game.locked_last_step() || self.plan.is_empty()) {
            self.plan = Self::search(&self.game.board_state());
        }
    }
}

impl From<TetrisAction> for crate::input::Action {
    fn from(action: TetrisAction) -> Self {
        use crate::input::Action;

        match action {
            TetrisAction::C => Action::C,
            TetrisAction::W => Action::W,
            TetrisAction::L => Action::L,
            TetrisAction::R => Action::R,
            TetrisAction::D => Action::D,
            TetrisAction::H => Action::H,
            TetrisAction::E => Action::E,
        }
    }
}

pub fn seed_bytes(mut state: u64) -> [u8; 16] {
    const MUL: u64 = 6364136223846793005;
    const INC: u64 = 11634580027462260723;
    let mut seed = [0u8; 16];
    for chunk in seed.chunks_exact_mut(4) {
        state = state.wrapping_mul(MUL).wrapping_add(INC);
        let xorshifted = (((state >> 18) ^ state) >> 27) as u32;
        let rot = (state >> 59) as u32;
        chunk.copy_from_slice(&xorshifted.rotate_right(rot).to_le_bytes());
    }
    seed
}

pub struct GarbageLine {
    pub num_rows_to_create: usize,
    pub ticks_till_applied: usize,
}

pub trait MultiPlayerBot {
    /// Create a new bot given the path to the resources dir.
    fn new(config: &Path) -> Self;

    /// Gets an action to perform based on the board state. This should be called
    /// every frame.
    fn get_move(&self) -> TetrisAction;

    /// Updates the current bot state assuming the player plays a given action.
    /// `p_actions[i]` is the action taken by player `i`. This should be called
    /// every frame.
    fn update_with(&mut self, p_actions: &[TetrisAction]);

    // adding for p6
    fn new_for_game(config: &Path, _player: usize, seed: u64) -> Self
    where
        Self: Sized,
    {
        Self::new(config)
    }
}

pub struct BadBot;

impl MultiPlayerBot for BadBot {
    fn new(_config: &Path) -> Self {
        BadBot
    }

    // hard-drops in place every frame
    fn get_move(&self) -> TetrisAction {
        TetrisAction::H
    }

    fn update_with(&mut self, p_actions: &[TetrisAction]) {
        // doesn't update
    }
}

/*
pub struct GoodBot {
    versus: Versus,
    plan: VecDeque<TetrisAction>,
}


fn board_bits(b: &[[CellState; 10]; 20]) -> [u16; 20] {
    let mut rows = [0u16; 20];
    for y in 0..20 {
        for x in 0..10 {
            if matches!(b[y][x], CellState::Filled) {
                rows[y] |= 1 << x;
            }
        }
    }
    rows
}

impl MultiPlayerBot for GoodBot {
    fn new(config: &Path) -> Self {
        let res = crate::resources::Resources::load(config)
            .expect("Failed to load Tetris resources");
        let versus = Versus::new(&res);
        let plan = MyBot::search(&versus.games[0].board_state());
        GoodBot { versus, plan }
    }

    fn new_for_game(config: &Path, _player: usize, _seed: u64) -> Self where Self: Sized {
        Self::new(config)
    }

    fn get_move(&self) -> TetrisAction {
        self.plan.front().copied().unwrap_or(TetrisAction::H)
    }

    fn update_with(&mut self, p_actions: &[TetrisAction]) {
        let me = p_actions.first().copied().unwrap_or(TetrisAction::E);
        let opp = p_actions.get(1).copied().unwrap_or(TetrisAction::E);
        self.versus.tick([me.into(), opp.into()]);

        if !self.versus.games[0].is_topped_out() {
            self.plan = MyBot::search(&self.versus.games[0].board_state());
        }
    }
}

*/

pub struct GoodBot {
    versus: Versus,
    plan: RefCell<VecDeque<TetrisAction>>,
    dirty: Cell<bool>,
}

impl MultiPlayerBot for GoodBot {
    fn new(config: &Path) -> Self {
        let res =
            crate::resources::Resources::load(config).expect("Failed to load Tetris resources");
        Self::from_res(res)
    }

    fn new_for_game(config: &Path, _player: usize, seed: u64) -> Self {
        let mut res =
            crate::resources::Resources::load(config).expect("Failed to load Tetris resources");
        res.config.random_seed = seed_bytes(seed);
        Self::from_res(res)
    }

    fn get_move(&self) -> TetrisAction {
        if self.dirty.replace(false) && !self.versus.games[0].is_topped_out() {
            *self.plan.borrow_mut() = MyBot::search(&self.versus.games[0].board_state());
        }
        self.plan
            .borrow()
            .front()
            .copied()
            .unwrap_or(TetrisAction::H)
    }

    /*
    fn update_with(&mut self, p_actions: &[TetrisAction]) {
        let me = p_actions.first().copied().unwrap_or(TetrisAction::E);
        let opp = p_actions.get(1).copied().unwrap_or(TetrisAction::E);
        self.versus.tick([me.into(), opp.into()]);
        self.dirty.set(true);
    } */
    fn update_with(&mut self, p_actions: &[TetrisAction]) {
        let me = p_actions.first().copied().unwrap_or(TetrisAction::E);
        let opp = p_actions.get(1).copied().unwrap_or(TetrisAction::E);
        self.versus.tick([me.into(), opp.into()]);

        let mut plan = self.plan.borrow_mut();
        if plan.front().copied() == Some(me) {
            plan.pop_front();
        } else {
            plan.clear(); // an E was applied, or the plan was wrong
        }
        if plan.is_empty() || self.versus.games[0].locked_last_step() {
            self.dirty.set(true);
        }
    }
}

impl GoodBot {
    fn from_res(res: crate::resources::Resources) -> Self {
        let versus = Versus::new(&res);
        let plan = MyBot::search(&versus.games[0].board_state());
        GoodBot {
            versus,
            plan: RefCell::new(plan),
            dirty: Cell::new(false),
        }
    }
}

pub struct WeakBot { inner: GoodBot, rng: Cell<u64> }

impl MultiPlayerBot for WeakBot {
    fn new(config: &Path) -> Self {
        Self { inner: GoodBot::new(config), rng: Cell::new(0x9E37_79B9_7F4A_7C15) }
    }
    fn new_for_game(config: &Path, player: usize, seed: u64) -> Self {
        let mix = (player as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        Self { inner: GoodBot::new_for_game(config, player, seed), rng: Cell::new((seed ^ mix) | 1) }
    }
    fn get_move(&self) -> TetrisAction {
        let mut x = self.rng.get();
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        self.rng.set(x);
        if x % 100 < 25 { return TetrisAction::E; } // skips the search too
        self.inner.get_move()
    }
    fn update_with(&mut self, p_actions: &[TetrisAction]) { self.inner.update_with(p_actions) }
}