use crate::board::{Board, Cell, Cells};
use crate::input::Action;
use crate::randomizer::BagRandomizer;
use crate::resources::Resources;
use crate::tetromino::{Rotation, Tetromino};

pub struct Game {
    board: Board,
    rando: BagRandomizer<Tetromino>,
    curr: Tetromino,
    curr_pos: Cell, //(i32, i32)
    curr_rot: Rotation,
    frames: u32,
    gravity: u32,
    num_rot: u32,
    topped: bool,
    res: Resources, 
    lines_cleared: usize,
}

impl Game {
    pub fn new(res: Resources) -> Self {
        let rando = BagRandomizer::from_parts(Tetromino::ALL.into_iter(), res.config.random_seed);
        let curr = *rando.cur();
        let gravity = res.config.gravity;
        let x: i32 = ((res.config.width - 1) / 2) as i32;
        let y: i32 = res.config.height as i32;

        Self {
            board: Board::new(),
            rando,
            curr,
            curr_pos: (x, y),
            curr_rot: Rotation::Zero,
            frames: 0,
            gravity,
            num_rot: 0,
            topped: false,
            res,
            lines_cleared: 0,
        }
    }
    pub fn is_topped_out(&self) -> bool {
        self.topped
    }
    fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let cells = self
            .curr
            .cells(self.curr_pos, self.curr_rot, &self.res)
            .map(|(x, y)| (x + dx, y + dy));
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
    }
    pub fn step(&mut self, action: Action) {
        // check here?
        if self.topped {
            return;
        }
        // current piece (first piece?)
        //let mut item = *self.rando.cur(); // initial piece

        // each frame
        let mut locked = false;
        let mut gravity = self.gravity;
        match action {
            // perform action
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
            Action::E => {} // no action
        }

        self.frames += 1; // incrementing number of frames 
        if (!self.board.collision(
            self.curr
                .cells(self.curr_pos, self.curr_rot, &self.res)
                .map(|(x, y)| (x, y - 1)),
        )) {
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
        }
    }
    pub fn serialize(&self) -> String {
        let cells = self.curr.cells(self.curr_pos, self.curr_rot, &self.res);
        let result = self.board.serialize(&cells[0..4]);
        //println!(result);
        result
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
            tetromino_row: self.curr_pos.1 as usize,
            tetromino_col: self.curr_pos.0 as usize,
            tetromino_rotation: self.curr_rot.index(),
            tetromino: self.curr.into(),
            board: grid,
        }
    }
}
