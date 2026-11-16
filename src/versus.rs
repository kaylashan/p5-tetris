use rand::SeedableRng;
use rand::Rng; // ??
use rand_xoshiro::Xoshiro128PlusPlus;

use crate::bot::{BoardState, GarbageLine}; 
use crate::game::Game;
use crate::input::{Action, parse};
use crate::resources::Resources;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Garbage {
    pub rows: usize,
    pub timer: usize,
}

pub struct Versus {
    pub games: [Game; 2],
    pub queues: [Vec<Garbage>; 2],
    rngs: [Xoshiro128PlusPlus; 2],
    delay: usize, // garbage_queue_time
    width: usize,
}

// total rows of pending garbage in queue
pub fn pending(q: &[Garbage]) -> usize {
    q.iter().map(|g| g.rows).sum()
}

pub fn cancel_oldest(q: &mut Vec<Garbage>, mut n: usize) {
    while n > 0 && !q.is_empty() {
        let take = n.min(q[0].rows);
        q[0].rows -= take;
        n -= take;
        if q[0].rows == 0 {
            q.remove(0);
        }
    }
}

impl Versus {
    pub fn new(res: &Resources) -> Self {
        let seed = res.config.random_seed;
        Versus {
            games: [Game::new(res.clone()), Game::new(res.clone())],
            queues: [Vec::new(), Vec::new()],
            rngs: [
                Xoshiro128PlusPlus::from_seed(seed),
                Xoshiro128PlusPlus::from_seed(seed),
            ],
            delay: res.config.garbage_queue_time as usize,
            width: res.config.width as usize,
        }
    }

    pub fn over(&self) -> bool {
        self.games[0].is_topped_out() || self.games[1].is_topped_out()
    }

    
    pub fn tick(&mut self, actions: [Action; 2]) {
        let [a0, a1] = actions;
        let lines = [self.games[0].step(a0), self.games[1].step(a1)];

        // s = lines sent; g = pending garbage before this tick's changes
        let s = [lines[0].saturating_sub(1), lines[1].saturating_sub(1)];
        let g = [pending(&self.queues[0]), pending(&self.queues[1])];

        // cancellation of pending garbage
        for i in 0..2 {
            cancel_oldest(&mut self.queues[i], s[i].min(g[i]));
        }
        // add excess onto opponent
        for i in 0..2 {
            if s[i] > g[i] {
                self.queues[1 - i].push(Garbage {
                    rows: s[i] - g[i],
                    timer: self.delay,
                });
            }
        }

        for i in 0..2 {
            let q = std::mem::take(&mut self.queues[i]);
            let (due, rest): (Vec<Garbage>, Vec<Garbage>) =
                q.into_iter().partition(|b| b.timer == 0);
            self.queues[i] = rest;

            if self.games[i].is_topped_out() {
                continue; // no garbage for topped out players
            }
            for b in due {
                let hole = self.rngs[i].next_u32() as usize % self.width; 
                self.games[i].apply_garbage(b.rows, hole); 
                if self.games[i].is_topped_out() {
                    break;
                }
            }
        }

        for q in self.queues.iter_mut() {
            for b in q.iter_mut() {
                b.timer = b.timer.saturating_sub(1);
            }
        }
    }

    // for the bot harness 

    pub fn board_states(&self) -> [BoardState; 2] {
        [self.games[0].board_state(), self.games[1].board_state()]
    }

    pub fn garbage_lines(&self, player: usize) -> Vec<GarbageLine> {
        self.queues[player]
            .iter()
            .map(|g| GarbageLine {
                num_rows_to_create: g.rows,
                ticks_till_applied: g.timer,
            })
            .collect()
    }

    // side by side boards
    pub fn serialize(&self) -> String {
        let l = self.games[0].serialize();
        let r = self.games[1].serialize();
        let mut out = String::new();
        for (a, b) in l.lines().zip(r.lines()) {
            out.push_str(a);
            out.push_str("    ");
            out.push_str(b);
            out.push('\n');
        }
        out
    }
}

pub fn simulate_multi(res: &Resources, inputs: &[Vec<Action>; 2]) -> String {
    let mut v = Versus::new(res);
    let n = inputs[0].len().max(inputs[1].len());
    for t in 0..n {
        let a = inputs[0].get(t).copied().unwrap_or(Action::E);
        let b = inputs[1].get(t).copied().unwrap_or(Action::E);
        v.tick([a, b]);
    }
    v.serialize()
}


#[cfg(test)]
mod tests {
    use super::*;

    fn g(rows: usize, timer: usize) -> Garbage {
        Garbage { rows, timer }
    }

    #[test]
    fn pending_sums_rows() {
        assert_eq!(pending(&[g(2, 5), g(3, 1)]), 5);
        assert_eq!(pending(&[]), 0);
    }

    #[test]
    fn cancel_shrinks_oldest_block() {
        let mut q = vec![g(3, 5), g(2, 8)];
        cancel_oldest(&mut q, 2);
        assert_eq!(q, vec![g(1, 5), g(2, 8)]);
    }

    #[test]
    fn cancel_spans_blocks_and_drops_empty_ones() {
        let mut q = vec![g(1, 5), g(2, 8), g(4, 9)];
        cancel_oldest(&mut q, 4);
        assert_eq!(q, vec![g(3, 9)]);
    }

    #[test]
    fn cancel_more_than_pending_empties_queue() {
        let mut q = vec![g(2, 5)];
        cancel_oldest(&mut q, 10);
        assert!(q.is_empty());
    } 

    
} 