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

    let path_dirs = path_value.split(":");

    /*
    let de = path_dirs
        .map(fs::read_dir)
        .flat_map(|readdir| readdir.unwrap().into_iter())
        .filter(|entry| not_dir(entry.as_ref().unwrap()))
        .filter(|entry| is_exe(entry.as_ref().unwrap()))
        .find(|entry| {
            entry.as_ref().unwrap().file_name().to_string_lossy() 
                == file_name}
                );
    */

    for dir in path_dirs {
        let dir_entries = match fs::read_dir(dir) {
            Ok(dir_entries) => dir_entries,
            Err(_e) => {
                //println!("read_dir({dir:?}) failed: {e}");
                continue;
            }
        };
        for entry_res in dir_entries {
            let entry = match entry_res {
                Ok(entry) => entry,
                Err(_e) =>  {
                    //println!("Error: {e}");
                    continue;
                },
            };
            let entry_metadata = match entry.metadata() {
                Ok(m) => m,
                Err(_e) => {
                    //println!("Error: {e}");
                    continue;
                },
            };

            if entry_metadata.file_type().is_dir() {
                continue;
            }

            if entry.file_name().to_string_lossy() == file_name {
                //println!("{file_name} is {}", entry.path().to_string_lossy());
                return Some(entry);
            }
        }
    }

    //println!("{}: not found", file_name);
    None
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
