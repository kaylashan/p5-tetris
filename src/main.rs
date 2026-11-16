mod board;
mod bot;
mod config;
mod game;
mod input;
mod randomizer;
mod resources;
mod tetromino;
mod versus; 
use clap::Parser;
use game::Game;
use resources::Resources;
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[arg(long)]
    resources: Option<PathBuf>,

    #[arg(long)]
    simulate_inputs_single_player: Option<PathBuf>, // file name

    #[arg(long)]
    simulate_inputs_multi_player: Vec<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {

    let args = Args::parse();
    //let res = Resources::load(&args.resources)?;
    let res_dir = args.resources.ok_or("--resources is required")?;
    let res = Resources::load(&res_dir)?;

    if let Some(path) = &args.simulate_inputs_single_player {
        let text = std::fs::read_to_string(path)?;
        let actions = input::parse(&text)?;

        let mut game = Game::new(res);
        for action in actions {
            if game.is_topped_out() {
                break;
            }
            game.step(action);
        }
        print!("{}", game.serialize());
        //Ok(())
    } else if !args.simulate_inputs_multi_player.is_empty() { // multi player
        let files = &args.simulate_inputs_multi_player;
        if files.len() != 2 {
            return Err("--simulate-inputs-multi-player must be given exactly twice".into());
        }
        let p1 = input::parse(&std::fs::read_to_string(&files[0])?)?;
        let p2 = input::parse(&std::fs::read_to_string(&files[1])?)?;
        print!("{}", versus::simulate_multi(&res, &[p1, p2]));
    
    }
    Ok(())
    //let text = std::fs::read_to_string(&args.simulate_inputs_single_player)?;
    //let actions = input::parse(&text)?;
    //let multi_text = std::fs::read_to_string(&args.simulate_inputs_multi_player)?;

}
