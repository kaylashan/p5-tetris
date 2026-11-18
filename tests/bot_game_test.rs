use p5_tetris::bot::{MyBot, SinglePlayerBot};
use p5_tetris::game::Game;
use p5_tetris::resources::Resources;

use std::path::Path;

#[test]
fn test_bot_full_game() {
    // Load existing Tetris configuration.
    let resources = Resources::load(Path::new("resources")).expect("Failed to load resources");

    // Create game and bot.
    let mut game = Game::new(resources);
    let mut bot = MyBot::new(std::path::Path::new("resources"));

    let mut frames = 0usize;
    let max_frames = 100_000;

    // Run the game until 40 lines or top-out.
    while !game.is_topped_out() && game.lines_cleared() < 40 && frames < max_frames {
        let state = game.board_state();
        let action = bot.get_move();

        if frames < 50 {
            println!(
                "Frame {}: piece={:?}, pos=({}, {}), rot={}, action={:?}",
                frames,
                state.tetromino,
                state.tetromino_col,
                state.tetromino_row,
                state.tetromino_rotation,
                action
            );
        }

        game.step(action.into());
        bot.update_with(action);
        frames += 1;
    }

    println!("Frames: {}", frames);
    println!("Lines cleared: {}", game.lines_cleared());
    println!("Topped out: {}", game.is_topped_out());
    println!("Final board:\n{}", game.serialize());

    assert!(game.lines_cleared() >= 40, "Bot failed to clear 40 lines");
}
