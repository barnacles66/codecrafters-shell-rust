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
        let mut separated = trimmed.split_whitespace();
        if "exit" == separated.next().unwrap() {
            return ExitCode::from(0); 
        }


        println!("{}: command not found", trimmed);
        input.clear();
    }
}
