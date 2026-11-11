use std::fs;
use crate::config::Config;
use std::collections::HashMap;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Tetrominos {
    pub states: [[[i32; 2]; 4]; 4],
    pub wall_kick: String,
}
#[derive(Debug, Deserialize)]
pub struct WallKicks{
    pub o: Vec<[i32;2]>, 
    pub r: Vec<[i32;2]>,
    pub t: Vec<[i32;2]>, 
    pub l: Vec<[i32;2]>, 

}

pub fn load_json(path: &str) -> Result<Config, Box<dyn std::error::Error>>{
    let text = fs::read_to_string(path)?;
    let config: Config = serde_json::from_str(&text)?;
    Ok(config)
}

pub fn load_tetrominoes(path: &str) -> Result<HashMap<String, Tetrominos>, Box<dyn std::error::Error>>{
    let text = fs::read_to_string(path)?;
    let tetrominoes: HashMap<String, Tetrominos> = serde_json::from_str(&text)?;
    Ok(tetrominoes)
}


pub fn load_wall_kicks(path: &str) -> Result<HashMap<String, WallKicks>, Box<dyn std::error::Error>>{
    let text = fs::read_to_string(path)?;
    let wall_kicks: HashMap<String, WallKicks> = serde_json::from_str(&text)?;
    Ok(wall_kicks)
}
    