//use std::fs;
use crate::config::Config;
use std::collections::HashMap;
use serde::{de::DeserializeOwned, Deserialize};
use std::{fs, path::Path};

#[derive(Debug, Deserialize)]
pub struct TetrominoDef {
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
/*
pub fn load_config(path: &str) -> Result<Config, Box<dyn std::error::Error>>{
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
} */
    
pub struct Resources {
    pub config: Config,
    pub tetrominoes: HashMap<String, TetrominoDef>,
    pub wall_kicks: HashMap<String, WallKicks>,
}

fn load_json<T: DeserializeOwned>(path: &Path) -> Result<T, Box<dyn std::error::Error>> {
    let text = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

impl Resources {
    pub fn load(dir: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Resources {
            config: load_json(&dir.join("config.json"))?,
            tetrominoes: load_json(&dir.join("tetrominoes.json"))?,
            wall_kicks: load_json(&dir.join("wall_kicks.json"))?,
        })
    }
}