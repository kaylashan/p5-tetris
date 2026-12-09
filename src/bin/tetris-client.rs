use std::path::Path;

use clap::{Parser, Subcommand};

use p5_tetris::bot::{GoodBot, MultiPlayerBot};
use p5_tetris::client::Client;

#[derive(Parser)]
#[command(name = "tetris-client")]
struct Args {
    #[arg(long)]
    server: String,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Register {
        #[arg(long)]
        username: String,
    },
    Leaderboard,
    Matchmake {
        #[arg(long)]
        username: String,
        #[arg(long)]
        resources: String,
    },
}

fn main() -> std::io::Result<()> {
    let args = Args::parse();

    match args.cmd {
        Cmd::Register { username } => {
            Client::register(&args.server, &username)?;
            println!("OK");
        }
        Cmd::Leaderboard => {
            let rows = Client::connect(&args.server)?.leaderboard()?;
            println!("LEADERBOARD {}", rows.len());
            for r in rows {
                println!(
                    "{} {} {} {} {} {}",
                    r.rank, r.username, r.elo, r.wins, r.losses, r.draws
                );
            }
        }
        Cmd::Matchmake { username, resources } => {
            let mut client = Client::connect(&args.server)?.with_username(&username);
            let game = client.matchmake()?;
            eprintln!("game start: player {} seed {}", game.player, game.seed);
            let result = game.play(|player, seed| {
                GoodBot::new_for_game(Path::new(&resources), player, seed)
            })?;
            println!("{result:?}");
        }
    }
    Ok(())
}