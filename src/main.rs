#[allow(unused_imports)]
use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {

    // Wait for user input

    let mut input = String::new();
    loop {
        print!("$ ");
        io::stdout().flush().unwrap();

        io::stdin().read_line(&mut input).unwrap();
        if input.trim().is_empty() {
            input.clear();
            continue;
        }

        let trimmed = input.trim();
        let pos = match trimmed.find(char::is_whitespace) {
            Some(pos) => pos,
            None => 0,
        };
        let (first, rest) = trimmed.split_at(pos);

        if "exit" == first {
            return ExitCode::from(0); 
        } else if "echo" == first {
            println!("{}", rest.trim_start());
        } else {
            println!("{}: command not found", trimmed);
        }

        input.clear();
    }
}
