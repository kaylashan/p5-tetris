use p5_tetris::bot::{BoardState, CellState, MyBot, SinglePlayerBot, TetrominoType};

#[test]
fn test_bot() {
    let mut bot = MyBot::new();

    let state = BoardState {
        tetromino_row: 20,
        tetromino_col: 4,
        tetromino_rotation: 0,
        tetromino: TetrominoType::J,
        board: [[CellState::Empty; 10]; 20],
    };

    let action = bot.get_move(&state);
    println!("Bot action: {:?}", action);
}
