mod board;
mod config;
mod resources;

fn main() {
    // let result = resources::load_json("resources/config.json");
    // let result =  resources::load_tetrominoes("resources/tetrominoes.json");
    let result =  resources::load_wall_kicks("resources/wall_kicks.json");
    match result {
    Ok(config) => println!("{:?}", config),
    Err(error) => eprintln!("{}", error),
    }
}
