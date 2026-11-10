use serde::Deserialize;

#[derive(Deserialize, Debug)]


pub struct Config {
    width: usize,   
    height: usize,
    gravity: u32,
    gravity_decrease: u32,
    lock_delay: u32,
    random_seed: [u8; 16]
}

