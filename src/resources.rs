use std::fs;
use crate::config::Config;

pub fn load_json(path: &str) -> Result<Config, Box<dyn std::error::Error>>{
    let text = fs::read_to_string(path)?;
    let config: Config = serde_json::from_str(&text)?;
    Ok(config)
}

    