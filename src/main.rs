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

#[derive (Debug)]
enum TokenType {
    SpStr,
    SqStr,
    Space,
}
use TokenType::*;

fn set_state(state: &mut i32, new_state: i32, _ch: char) {
    *state = new_state;
    //println!("{ch}: moving to {new_state}");
}

fn add_token(v: &mut Vec<(TokenType, String)>, token_type: TokenType, token: &mut String) {
    //println!("Added {} of type {:?}", token, token_type);
    v.push( (token_type, token.clone()) );
    token.clear();
}

fn get_tokens(rest: &str) -> Vec<(TokenType, String)> {
    let mut state = 0;

    let mut token = String::with_capacity(15);
    let mut v = Vec::<(TokenType, String)>::new();

    //println!("rest: {rest}");

    for ch in rest.chars() {
        match ch {
            ' '  => {
                match state {
                    0 => {
                        set_state(&mut state, 1, ch);
                    },
                    1 => {
                        set_state(&mut state, 1, ch);
                    },
                    2 => {
                        token.push(ch);
                        set_state(&mut state, 4, ch);
                    },
                    3 => {
                        v.push( (SpStr, token.clone()) );
                        token.clear();
                        set_state(&mut state, 1, ch);
                        //println!("Added SpStr");
                    },
                    4 => {
                        token.push(ch);
                        set_state(&mut state, 4, ch);
                    },
                    _ => {
                        //println!("Unexpected: got space in {state}");
                    },
                }
            },
            '\'' => {
                match state {
                    0 => {
                        set_state(&mut state, 2, ch);
                    },
                    1 => {
                        add_token(&mut v, Space, &mut "".to_string());
                        set_state(&mut state, 2, ch);
                    },
                    2 => {
                        set_state(&mut state, 0, ch);
                    },
                    3 => {
                        add_token(&mut v, SpStr, &mut token);
                        set_state(&mut state, 2, ch);
                    },
                    4 => {
                        add_token(&mut v, SqStr, &mut token);
                        set_state(&mut state, 0, ch);
                    },
                    _ => {
                        println!("Unexpected: got single-quote in {state}");
                    },
                }
            },
            _ => {
                match state {
                    0 => {
                        token.push(ch);
                        set_state(&mut state, 3, ch);
                    },
                    1 => {
                        add_token(&mut v, Space, &mut "".to_string());
                        set_state(&mut state, 3, ch);
                        token.push(ch);
                    },
                    2 => {
                        token.push(ch);
                        set_state(&mut state, 4, ch);
                    },
                    3 => {
                        token.push(ch);
                        set_state(&mut state, 3, ch);
                    },
                    4 => {
                        token.push(ch);
                        set_state(&mut state, 4, ch);
                    },
                    _ => {
                        println!("Unexpected: got {ch} in {state}");
                    },
                }
            },
        }
    }

    /* On end of string */
    match state {
        0 => {},
        1 => {},
        2 => {},
        3 => {
            v.push( (SpStr, token.clone()) );
            token.clear();
        },
        4 => {},
        _ => {},
    }

    add_token(&mut v, Space, &mut "".to_string());

    v

}

/*
fn get_squote_args<'a>(rest: &'a str) -> Vec<&'a str> {

    let mut v = Vec::<&str>::new();
    let mut buff = rest;
    loop {
        let Some(oquote) = buff.find("'") else {
            break;
        };

        let Some(quote_begin) = buff.get(oquote+1..) else {
            break;
        };

        let Some(equote) = quote_begin.find("'") else {
            break;
        };

        let Some(quoted_arg) = quote_begin.get(0..equote) else {
            break;
        };

        if !quoted_arg.is_empty() {
            v.push(quoted_arg);
        }

        let Some(remaining) = quote_begin.get(equote+1..) else {
            break;
        };
        buff = remaining;

        continue;
    }

    v
}
*/

fn get_args(rest: &str) -> Vec<String> {
    let tokens = get_tokens(rest);
    //println!("Tokens: {tokens:?}");
    let mut v = Vec::<String>::new();

    let mut arg = String::new();
    for token in tokens {
        match token.0 {
            SpStr => arg.push_str(&token.1),
            SqStr => arg.push_str(&token.1),
            Space => {
                if !arg.is_empty() {
                    v.push(arg.clone());
                    arg.clear();
                }
            },
        }
    }

    //println!("Args: {v:?}");

    v


      /*
    let mut v = get_squote_args(rest);
    if !v.is_empty() {
        return v;
    }

    rest.split(char::is_whitespace)
        .filter(|arg| !arg.is_empty())
        .for_each(|arg| {
            v.push(arg);
        });

    v
    */
}

fn process_cmdline(first: &str, rest: &str) {
    let mut cmd = Command::new(first);

    let v = get_args(rest);
    v.into_iter().for_each(|arg| {
        //println!("arg: {arg}, len: {}", arg.len());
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

    let v = get_args(rest);
    if v.is_empty() {
        return;
    }

    v.into_iter().for_each(|arg| print!("{arg} "));
    println!();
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
