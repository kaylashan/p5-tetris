mod board;
mod config;
mod resources;
fn main() {
    let result = resources::load_json("resources/config.json");
    match result {
    Ok(config) => println!("{:?}", config),
    Err(error) => eprintln!("{}", error),
    }
}
