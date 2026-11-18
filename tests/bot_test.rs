use p5_tetris::bot::{BoardState, CellState, MyBot, SinglePlayerBot, TetrominoType};
use std::path::PathBuf;

#[test]
fn test_bot() {
    let mut bot = MyBot::new(std::path::Path::new("resources"));

    let state = BoardState {
        tetromino_row: 20,
        tetromino_col: 4,
        tetromino_rotation: 0,
        tetromino: TetrominoType::J,
        board: [[CellState::Empty; 10]; 20],
    };

    let action = bot.get_move();
    println!("Bot action: {:?}", action);
}
