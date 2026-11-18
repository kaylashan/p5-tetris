use crate::board::{Board, Cell, Cells};
use crate::input::Action;
use crate::randomizer::BagRandomizer;
use crate::resources::Resources;
use crate::tetromino::{Rotation, Tetromino};

// combined struct for a piece with position and rotation
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PieceState {
    pub pos: Cell,
    pub rot: Rotation,
}

pub struct Game {
    board: Board,
    rando: BagRandomizer<Tetromino>,
    curr: Tetromino,
    //curr_pos: Cell, //(i32, i32)
    //curr_rot: Rotation,
    piece: PieceState,
    frames: u32,
    gravity: u32,
    num_rot: u32,
    topped: bool,
    res: Resources,
    lines_cleared: usize,
    last_locked: bool,
}

pub fn spawn_state(res: &Resources) -> PieceState {
    PieceState {
        pos: (
            ((res.config.width - 1) / 2) as i32,
            res.config.height as i32,
        ),
        rot: Rotation::Zero,
    }
}

// returning the cells
pub fn piece_cells(res: &Resources, t: Tetromino, s: PieceState) -> Cells {
    t.cells(s.pos, s.rot, res)
}

// returns a new piece if possible
pub fn shift(
    res: &Resources,
    board: &Board,
    t: Tetromino,
    s: PieceState,
    dx: i32,
    dy: i32,
) -> Option<PieceState> {
    let n = PieceState {
        pos: (s.pos.0 + dx, s.pos.1 + dy),
        rot: s.rot,
    };
    (!board.collision(piece_cells(res, t, n))).then_some(n)
}

// rotates if possible
pub fn rotate(
    res: &Resources,
    board: &Board,
    t: Tetromino,
    s: PieceState,
    cw: bool,
) -> Option<PieceState> {
    let new_rot = if cw { s.rot.cw() } else { s.rot.ccw() };
    for (dx, dy) in t.kicks(res, s.rot, new_rot) {
        let n = PieceState {
            pos: (s.pos.0 + dx, s.pos.1 + dy),
            rot: new_rot,
        };
        if !board.collision(piece_cells(res, t, n)) {
            return Some(n);
        }
    }
    None
}

pub fn hard_drop(res: &Resources, board: &Board, t: Tetromino, mut s: PieceState) -> PieceState {
    while let Some(n) = shift(res, board, t, s, 0, -1) {
        s = n;
    }
    s
}

impl Game {
    pub fn new(res: Resources) -> Self {
        let rando = BagRandomizer::from_parts(Tetromino::ALL.into_iter(), res.config.random_seed);
        let curr = *rando.cur();
        let gravity = res.config.gravity;
        //let x: i32 = ((res.config.width-1)/2) as i32;
        //let y: i32 = res.config.height as i32;
        let piece = spawn_state(&res);
        Self {
            board: Board::new(),
            rando,
            curr,
            //curr_pos: (x, y),
            piece,
            //curr_rot: Rotation::Zero,
            frames: 0,
            gravity,
            num_rot: 0,
            topped: false,
            res,
            lines_cleared: 0,
            last_locked: false,
        }
    }
    pub fn is_topped_out(&self) -> bool {
        self.topped
    }
    /*
    fn try_move(&mut self, dx: i32,dy: i32) -> bool {
        let cells = self.curr.cells(self.curr_pos, self.curr_rot, &self.res).map(|(x,y)| (x + dx, y + dy));
        if !self.board.collision(cells) {
            self.curr_pos = (self.curr_pos.0 + dx, self.curr_pos.1 + dy);
            return true;
        }
        return false; // move failed
    }
    fn try_rot(&mut self, cw: bool) -> bool {
        let new_rot = if cw {
            self.curr_rot.cw()
        } else {
            self.curr_rot.ccw()
        };
        for (dx, dy) in self.curr.kicks(&self.res, self.curr_rot, new_rot) {
            let pos = (self.curr_pos.0 + dx, self.curr_pos.1 + dy);
            let cells = self.curr.cells(pos, new_rot, &self.res);
            if !self.board.collision(cells) {
                self.curr_pos = pos;
                self.curr_rot = new_rot;
                self.num_rot += 1;
                return true;
            }
        }
        return false; // move failed
    } */
    pub fn step(&mut self, action: Action) -> usize {
        // check here?
        self.last_locked = false;
        if self.topped {
            return 0;
        }
        // current piece (first piece?)
        //let mut item = *self.rando.cur(); // initial piece

        // each frame
        let mut locked = false;
        let mut gravity = self.gravity;
        match action {
            // perform action
            Action::C | Action::W => {
                let cw = matches!(action, Action::C);
                if let Some(s) = rotate(&self.res, &self.board, self.curr, self.piece, cw) {
                    self.piece = s;
                    self.num_rot += 1;
                }
            }
            Action::L => {
                if let Some(s) = shift(&self.res, &self.board, self.curr, self.piece, -1, 0) {
                    self.piece = s;
                }
            }
            Action::R => {
                if let Some(s) = shift(&self.res, &self.board, self.curr, self.piece, 1, 0) {
                    self.piece = s;
                }
            }
            Action::D => {
                gravity = gravity - &self.res.config.gravity_decrease;
            }
            Action::H => {
                self.piece = hard_drop(&self.res, &self.board, self.curr, self.piece);
                locked = true;
            }
            Action::E => {} /*
                            Action::C => {
                                self.try_rot(true);
                            }
                            Action::W => {
                                self.try_rot(false);
                            }
                            Action::L => {
                                let _ = self.try_move(-1, 0);
                            }
                            Action::R => {
                                let _ = self.try_move(1, 0);
                            }
                            Action::D => {
                                gravity = gravity - &self.res.config.gravity_decrease;
                            }
                            Action::H => {
                                /*
                                for y in (0..self.curr_pos.1).rev() {
                                    if !try_move(0, -1) { // failed
                                        for (x, y) in self.curr.cells(self.curr_pos, self.curr_rot, &self.res) {
                                            if y >= 20 {
                                                self.topped = true;
                                            }
                                        }
                                        break; // break out of loop
                                    }

                                } */

                                while self.try_move(0, -1) {}
                                locked = true;
                            }
                            Action::E => {} // no action */
        }

        self.frames += 1; // incrementing number of frames 

        match shift(&self.res, &self.board, self.curr, self.piece, 0, -1) {
            Some(s) => {
                if self.frames >= gravity {
                    self.piece = s;
                    self.frames = 0;
                    self.num_rot = 0;
                }
            }
            None => {
                if self.frames >= self.res.config.lock_delay {
                    locked = true;
                }
            }
        }

        if locked {
            return self.lock_piece();
        } else {
            return 0;
        }
        /*
        if (!self.board.collision(self.curr.cells(self.curr_pos, self.curr_rot, &self.res).map(|(x, y)| (x, y-1)))) {
            if (self.frames >= gravity) {
                self.curr_pos = (self.curr_pos.0, self.curr_pos.1 - 1); // move down 1
                self.frames = 0;
                self.num_rot = 0;
            }
        } else if self.frames >= self.res.config.lock_delay {
            //self.board.lock(&self.curr.cells(self.curr_pos, self.curr_rot, &self.res));
            locked = true;
        }

        if locked {
            self.board
                .lock(&self.curr.cells(self.curr_pos, self.curr_rot, &self.res));

            // top out check
            for (x, y) in self.curr.cells(self.curr_pos, self.curr_rot, &self.res) {
                if y >= self.res.config.height as i32 {
                    self.topped = true;
                }
            }

            if !self.topped {
                let gone = self.board.line_clear();
                self.lines_cleared += gone;
            } // clearing}

            if !self.topped {
                self.rando.next();
                self.curr = *self.rando.cur();
                self.curr_pos = (4, 20); // column 4, row 20
                self.curr_rot = Rotation::Zero;
                self.frames = 0;
            } else {
                // end game
                // don't need this?
            }

        }*/
    }
    fn lock_piece(&mut self) -> usize {
        self.last_locked = true;
        let cells = piece_cells(&self.res, self.curr, self.piece);
        self.board.lock(&cells);

        if cells
            .iter()
            .any(|&(_, y)| y >= self.res.config.height as i32)
        {
            self.topped = true;
            return 0;
        }

        //let _lines = self.board.line_clear();
        //self.lines_cleared += self.board.line_clear();
        let n = self.board.line_clear();
        self.lines_cleared += n;

        //spawning
        self.rando.next();
        self.curr = *self.rando.cur();
        self.piece = spawn_state(&self.res);
        self.frames = 0;
        return n;
    }

    pub fn serialize(&self) -> String {
        //let cells = self.curr.cells(self.curr_pos, self.curr_rot, &self.res);
        let cells = piece_cells(&self.res, self.curr, self.piece);
        self.board.serialize(&cells[0..4])
        //let result = self.board.serialize(&cells[0..4]);
        //println!(result);
        //result
    }
    pub fn lines_cleared(&self) -> usize {
        self.lines_cleared
    }

    pub fn board_state(&self) -> crate::bot::BoardState {
        use crate::bot::{BoardState, CellState};

        let mut grid = [[CellState::Empty; 10]; 20];

        for y in 0..20 {
            for x in 0..10 {
                if self.board.get_cell(x, y) {
                    grid[y][x] = CellState::Filled;
                }
            }
        }

        BoardState {
            tetromino_row: self.piece.pos.1 as usize,
            tetromino_col: self.piece.pos.0 as usize,
            tetromino_rotation: self.piece.rot.index(),
            tetromino: self.curr.into(),
            board: grid,
        }
    }
    pub fn apply_garbage(&mut self, rows: usize, hole: usize) {
        if self.board.add_garbage(rows, hole) {
            self.topped = true;
        }
    }
    pub fn locked_last_step(&self) -> bool {
        self.last_locked
    }
}
