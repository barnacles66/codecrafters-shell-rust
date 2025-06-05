#[allow(unused_imports)]
use std::io::{self, Write};
use std::process::{ExitCode, Command};
use std::env;
use std::fs;

fn get_first_rest(buffer: &str) -> (&str, &str) {
    let pos = match buffer.trim().find(char::is_whitespace) {
        Some(p) => p,
        None => buffer.len() ,
    };

    buffer.split_at(pos)
}

fn process_cmdline(first: &str, rest: &str) {
    let mut cmd = Command::new(first);

    rest.split(char::is_whitespace)
        .for_each(|arg| {
            cmd.arg(arg);
        });

    let mut child = match cmd.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                println!("{}: command not found", first);
            } else {
                println!("{e}");
            }
            return;
        }
    };

    match child.wait() {
        Ok(_) => (),
        Err(e) => {
            println!("{e}");
        },
    }
}

fn process_exit(_rest: &str) {
    std::process::exit(0);
}

fn process_echo(rest: &str) {
    if rest.is_empty() {
        return;
    }

    println!("{}", rest);
}

fn find_file(file_name: &str) -> Option<fs::DirEntry> {
    let path_value = match env::var("PATH") {
        Ok(value) => value,
        Err(e) => {
            println!("Failed to get $PATH: {e}");
            "".to_string()
        },
    };


    let it = path_value.split(":")
        .map(fs::read_dir)
        .filter_map(|res| res.ok())
        .flatten()
        .filter_map(|res| res.ok())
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
        let (first, rest) = (first.trim(), rest.trim());
        
        match first {
            "exit" => process_exit(rest),
            "echo" => process_echo(rest),
            "type" => process_type(rest),
            _ => process_cmdline(first, rest),
        }

        input.clear();
    }
}
