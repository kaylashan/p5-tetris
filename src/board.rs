use crate::bot::{BoardState, CellState};

pub const WIDTH: usize = 10;
pub const HEIGHT: usize = 20;
#[derive(Clone, Debug)]
pub struct Board {
    grid: [[bool; WIDTH]; HEIGHT + 2],
}

pub type Cell = (i32, i32);
pub type Cells = [Cell; 4];

fn absolute_cells(pos: (i32, i32), offsets: &[[i32; 2]; 4]) -> Cells {
    offsets.map(|[x, y]| (x + pos.0, y + pos.1))
}

pub struct Features {
    pub total_height: i32,
    pub max_height: i32,
    pub holes: i32,
    pub bumpiness: i32,
}

impl Board {
    pub fn new() -> Self {
        Board {
            grid: [[false; WIDTH]; HEIGHT + 2],
        }
    }

    // returns true if collision
    pub fn collision(&self, cells: Cells) -> bool {
        for (x, y) in cells {
            if x < 0 || x >= WIDTH as i32 || y < 0 || y >= (HEIGHT + 2) as i32 {
                return true;
            }
            /*
            if y >= (HEIGHT + 2) as i32 {
                continue;
            } */
            if self.grid[y as usize][x as usize] {
                return true;
            }
        }
        return false;
    }

    pub fn line_clear(&mut self) -> usize {
        let mut kept: Vec<[bool; WIDTH]> = self
            .grid
            .iter()
            .filter(|row| !row.iter().all(|&c| c))
            .copied()
            .collect();
        let cleared = HEIGHT + 2 - kept.len();
        kept.resize(HEIGHT + 2, [false; WIDTH]);
        for (i, row) in kept.into_iter().enumerate() {
            self.grid[i] = row;
        }
        cleared
    }

    pub fn lock(&mut self, cells: &Cells) {
        for &(x, y) in cells {
            self.grid[y as usize][x as usize] = true;
        }
    }

    pub fn serialize(&self, cells: &[(i32, i32)]) -> String {
        let mut result = String::new();
        for y in (0..(HEIGHT + 2)).rev() {
            // starts from top
            for x in 0..(WIDTH) {
                if cells.contains(&(x as i32, y as i32)) {
                    result.push('o');
                } else {
                    if self.grid[y][x] {
                        result.push('o');
                    } else {
                        result.push('.');
                    }
                }
            }
            result.push('\n');
        }
        result
    }

    // BOT FUNCTIONS
    pub fn from_board_state(bs: &BoardState) -> Self {
        let mut b = Board::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                b.grid[y][x] = matches!(bs.board[y][x], CellState::Filled);
            }
        }
        b
    }
    // height of each column
    pub fn column_heights(&self) -> [i32; WIDTH] {
        let mut h = [0i32; WIDTH];
        for x in 0..WIDTH {
            for y in (0..HEIGHT + 2).rev() {
                if self.grid[y][x] {
                    h[x] = y as i32 + 1;
                    break;
                }
            }
        }
        h
    }

    pub fn holes(&self) -> i32 {
        let h = self.column_heights();
        let mut holes = 0;
        for x in 0..WIDTH {
            for y in 0..h[x] as usize {
                if !self.grid[y][x] {
                    // empty space
                    holes += 1;
                }
            }
        }
        holes
    }

    pub fn features(&self) -> Features {
        let h = self.column_heights();
        Features {
            total_height: h.iter().sum(),
            max_height: *h.iter().max().unwrap(),
            holes: self.holes(),
            bumpiness: h.windows(2).map(|w| (w[0] - w[1]).abs()).sum(), // summing diff between each column to get variation
        }
    }

    pub fn get_cell(&self, x: usize, y: usize) -> bool {
        self.grid[y][x]
    }

    pub fn add_garbage(&mut self, rows: usize, hole: usize) -> bool {
        let topped = rows > HEIGHT
            || self.grid[HEIGHT.saturating_sub(rows)..]
                .iter()
                .any(|r| r.iter().any(|&c| c));
        for y in (0..HEIGHT + 2).rev() {
            self.grid[y] = if y >= rows {
                self.grid[y - rows]
            } else {
                let mut r = [true; WIDTH];
                r[hole] = false;
                r
            };
        }
        topped
    }
}
