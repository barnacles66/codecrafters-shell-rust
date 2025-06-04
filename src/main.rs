#[allow(unused_imports)]
use std::io::{self, Write};
use std::process::ExitCode;

fn get_first_rest<'a>(buffer: &'a str) -> (&'a str, &'a str) {
    let pos = match buffer.trim().find(char::is_whitespace) {
        Some(p) => p,
        None => buffer.len() ,
    };

    buffer.split_at(pos)
}

fn process_unknown(input: &str) {
    println!("{}: command not found", input.trim());
}

fn process_exit(_rest: &str) {
    std::process::exit(0);
}

fn process_echo(rest: &str) {
    let rest = rest.trim();
    if rest.is_empty() {
        return;
    }

    println!("{}", rest);
}

fn process_type(rest: &str) {

    /*
    let pos = match rest.trim().find(char::is_whitespace) {
        Some(p) => p,
        None => rest.len() ,
    };
    let (first, rest) = rest.split_at(pos);
    */

    let (first, rest) = get_first_rest(rest);
    let (first, _rest) = (first.trim(), rest.trim());

    
    if first == "exit" || first == "echo" || first == "type" {
        println!("{} is a shell builtin", first);
    } else {
        println!("{}: not found", first);
    }

}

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

        let (first, rest) = get_first_rest(&input);
        let first = first.trim();
        
        match first {
            "exit" => process_exit(rest),
            "echo" => process_echo(rest),
            "type" => process_type(rest),
            _ => process_unknown(&input),
        }

        input.clear();
    }
}
