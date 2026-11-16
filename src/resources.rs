//use std::fs;
use crate::config::Config;
use serde::{Deserialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::{fs, path::Path};

#[derive(Debug, Deserialize, Clone)]
pub struct TetrominoDef {
    pub states: [[[i32; 2]; 4]; 4],
    pub wall_kick: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct WallKicks {
    pub o: Vec<[i32; 2]>,
    pub r: Vec<[i32; 2]>,
    pub t: Vec<[i32; 2]>,
    pub l: Vec<[i32; 2]>,
}

#[derive(Clone)]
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
