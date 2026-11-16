mod board;
mod bot;
mod config;
mod game;
mod input;
mod randomizer;
mod resources;
mod tetromino;
use clap::Parser;
use game::Game;
use resources::Resources;
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[arg(long)]
    simulate_inputs_single_player: PathBuf, // file name

    #[arg(long)]
    resources: PathBuf,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {

    let args = Args::parse();
    let res = Resources::load(&args.resources)?;
    let text = std::fs::read_to_string(&args.simulate_inputs_single_player)?;
    let actions = input::parse(&text)?;

    let mut game = Game::new(res);
    for action in actions {
        if game.is_topped_out() {
            break;
        }
        game.step(action);
    }
    print!("{}", game.serialize());
    //println!();
    Ok(())
}
