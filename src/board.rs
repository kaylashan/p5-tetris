const WIDTH: usize = 10;
const HEIGHT: usize = 20;
#[derive(Clone, Debug)]
pub struct Board {
    grid: [[bool; WIDTH]; HEIGHT + 2],
}

pub type Cell = (i32, i32);
pub type Cells = [Cell; 4];

fn absolute_cells(pos: (i32, i32), offsets: &[[i32; 2]; 4]) -> Cells {
    offsets.map(|[x, y]| (x + pos.0, y + pos.1))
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
            if x < 0 || x >= WIDTH as i32 || y < 0 {
                return true;
            }
            if y >= (HEIGHT + 2) as i32 {
                continue;
            }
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
    pub fn get_cell(&self, x: usize, y: usize) -> bool {
        self.grid[y][x]
    }
}
