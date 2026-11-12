mod board;
mod config;
mod resources;
mod input; mod game; mod tetromino; mod randomizer;
use game::Game;
use std::path::{Path, PathBuf};
use clap::Parser; 
use resources::Resources;    

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[arg(long)]
    simulate_inputs_single_player: PathBuf, // file name 

    #[arg(long)]
    resources: PathBuf, 
}

fn main()-> Result<(), Box<dyn std::error::Error>>  {
    // let result = resources::load_json("resources/config.json");
    // let result =  resources::load_tetrominoes("resources/tetrominoes.json");
    // let result =  resources::load_wall_kicks("resources/wall_kicks.json");
    // match result {
    // Ok(config) => println!("{:?}", config),
    // Err(error) => eprintln!("{}", error),
    //}
    let args = Args::parse(); 
    let res = Resources::load(&args.resources)?; 
    /* 
    match result { 
        Ok(res) => println!("{:?}", config),
        Err(error) => eprintln!("{}", error),
    } */ 
    let text = std::fs::read_to_string(&args.simulate_inputs_single_player)?;
    let actions = input::parse(&text)?;

    let mut game = Game::new(res);
    for action in actions {
        if game.is_topped_out() { break; }
        game.step(action);
    }
    print!("{}", game.serialize());
    //println!(); 
    Ok(())

}
