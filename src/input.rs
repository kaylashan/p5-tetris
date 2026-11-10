#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    C, 
    W, 
    L, 
    R, 
    D, 
    H, 
    E,
}

pub fn parse(input: &str) -> Result<Vec<Action>, String> {
    let mut result = Vec::new(); 
    for c in input.chars() {
        match c {
            'C' => result.push(Action::C), 
            'W' => result.push(Action::W), 
            'L' => result.push(Action::L), 
            'R' => result.push(Action::R), 
            'D' => result.push(Action::D), 
            'H' => result.push(Action::H), 
            'E' => result.push(Action::E), 
            c if c.is_whitespace() => {}, 
            _ => return Err(format!("invalid input character: {:?}", c)),
        }
    }
    Ok(result)
}