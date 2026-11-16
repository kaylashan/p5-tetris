use crate::config::Config;
use crate::resources::{Resources, TetrominoDef, WallKicks};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tetromino {
    J,
    L,
    S,
    T,
    Z,
    O,
    I,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rotation {
    Zero,
    R,
    Two,
    L,
}

pub fn kick_table(k: &WallKicks, rot: Rotation) -> &Vec<[i32; 2]> {
    match rot {
        Rotation::Zero => &k.o,
        Rotation::R => &k.r,
        Rotation::Two => &k.t,
        Rotation::L => &k.l,
    }
}

impl Tetromino {
    pub const ALL: [Tetromino; 7] = [
        Tetromino::I,
        Tetromino::J,
        Tetromino::L,
        Tetromino::O,
        Tetromino::S,
        Tetromino::T,
        Tetromino::Z,
    ];
    pub fn def<'a>(&self, res: &'a Resources) -> &'a TetrominoDef {
        // fill out using resources tetromino def
        let key = match self {
            Tetromino::J => "j",
            Tetromino::L => "l",
            Tetromino::S => "s",
            Tetromino::T => "t",
            Tetromino::Z => "z",
            Tetromino::O => "o",
            Tetromino::I => "i",
        };
        &res.tetrominoes[key]
    }
    pub fn cells(&self, pos: (i32, i32), rot: Rotation, res: &Resources) -> [(i32, i32); 4] {
        self.def(res).states[rot.index()].map(|[x, y]| (pos.0 + x, pos.1 + y))
    }
    pub fn kicks(&self, res: &Resources, from: Rotation, to: Rotation) -> Vec<(i32, i32)> {
        let table = &res.wall_kicks[&self.def(res).wall_kick];
        let a = kick_table(table, from);
        let b = kick_table(table, to);
        a.iter()
            .zip(b.iter())
            .map(|(f, t)| (f[0] - t[0], f[1] - t[1]))
            .collect()
    }
}

impl Rotation {
    // indexing reflecting the order in the json
    pub fn index(self) -> usize {
        match self {
            Rotation::Zero => 0,
            Rotation::R => 1,
            Rotation::Two => 2,
            Rotation::L => 3,
        }
    }

    pub fn cw(self) -> Rotation {
        match self {
            Rotation::Zero => Rotation::R,
            Rotation::R => Rotation::Two,
            Rotation::Two => Rotation::L,
            Rotation::L => Rotation::Zero,
        }
    }
    pub fn ccw(self) -> Rotation {
        match self {
            Rotation::Zero => Rotation::L,
            Rotation::R => Rotation::Zero,
            Rotation::Two => Rotation::R,
            Rotation::L => Rotation::Two,
        }
    }
}

impl From<Tetromino> for crate::bot::TetrominoType {
    fn from(t: Tetromino) -> Self {
        use crate::bot::TetrominoType;

        match t {
            Tetromino::I => TetrominoType::I,
            Tetromino::J => TetrominoType::J,
            Tetromino::L => TetrominoType::L,
            Tetromino::O => TetrominoType::O,
            Tetromino::S => TetrominoType::S,
            Tetromino::Z => TetrominoType::Z,
            Tetromino::T => TetrominoType::T,
        }
    }
}
