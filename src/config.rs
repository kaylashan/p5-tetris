use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]

pub struct Config {
    pub width: usize,
    pub height: usize,
    pub gravity: u32,
    pub gravity_decrease: u32,
    pub lock_delay: u32,
    pub random_seed: [u8; 16],
    pub garbage_queue_time: u32,
}
