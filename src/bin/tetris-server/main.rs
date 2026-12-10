mod multi_process;
mod common;
mod threads;
mod async_process; 

use clap::Parser;
use common::{Config, Mode};
use p5_tetris::resources::Resources;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == multi_process::CHILD_ARG) {
        return multi_process::run_child(args.collect());
    }

    let config = Config::parse();
    common::raise_fd_limit();

    // Fail at startup, not at the first game, if the resources are bad.
    let resources = Resources::load(&config.resources).expect("failed to load resources");
    for dir in [&config.trace_dir, &config.tick_stats].into_iter().flatten() {
        std::fs::create_dir_all(dir)?;
    }

    // match config.mode {
    //     Mode::MultiProcess => multi_process::run(config),
    //     Mode::Async => async_process::run(config), 
    //     _ => Err(std::io::Error::other("not set up")),
    // }
    match config.mode {
    Mode::MultiProcess => multi_process::run(config),
    Mode::Async => async_process::run(config),
    Mode::Threads => threads::run(config),
    }
}