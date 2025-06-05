#[allow(unused_imports)]
use std::io::{self, Write};
use std::process::ExitCode;
use std::env;
use std::fs;

fn get_first_rest(buffer: &str) -> (&str, &str) {
    let pos = match buffer.trim().find(char::is_whitespace) {
        Some(p) => p,
        None => buffer.len() ,
    };

    buffer.split_at(pos)
}

fn process_unknown(trimmed: &str) {
    println!("{}: command not found", trimmed);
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

/*
fn not_dir(entry: &fs::DirEntry) -> bool {
    !entry.metadata().unwrap().is_dir()
}

fn is_exe(_entry: &fs::DirEntry) -> bool {
    true
}
*/

fn find_file(file_name: &str) -> Option<fs::DirEntry> {
    let path_value = match env::var("PATH") {
        Ok(value) => value,
        Err(e) => {
            println!("Failed to get $PATH: {e}");
            "".to_string()
        },
    };


    let it = path_value.split(":")
        .map(|path| fs::read_dir(path))
        .filter(|res| res.is_ok())
        .map(|res| res.unwrap())
        .flatten()
        .filter(|res| res.is_ok())
        .map(|res| res.unwrap())
        .filter(|dir_entry| 
            match dir_entry.metadata() {
                Ok(m) => !m.is_dir(),
                Err(_) => false,
            })
        .find(|dir_entry| {
            dir_entry.file_name().to_string_lossy() == file_name 
        });

    it
}

fn process_type(rest: &str) {

    let (first, rest) = get_first_rest(rest);
    let (first, _rest) = (first.trim(), rest.trim());

    
    if first == "exit" || first == "echo" || first == "type" {
        println!("{} is a shell builtin", first);
    } else {
        match find_file(first) {
            Some(entry) => println!("{first} is {}", entry.path().to_string_lossy()),
            None => println!("{}: not found", first),
        }
    }

}

fn main() -> ExitCode {

    // Wait for user input

    let mut input = String::new();
    loop {
        print!("$ ");
        io::stdout().flush().unwrap();

        io::stdin().read_line(&mut input).unwrap();
        let trimmed = input.trim();
        if trimmed.is_empty() {
            input.clear();
            continue;
        }

        let (first, rest) = get_first_rest(&input);
        let first = first.trim();
        
        match first {
            "exit" => process_exit(rest),
            "echo" => process_echo(rest),
            "type" => process_type(rest),
            _ => process_unknown(trimmed),
        }

        input.clear();
    }
}
