#[allow(unused_imports)]
use std::io::{self, Write};
use std::process::{ExitCode, Command};
use std::env;
use std::fs;
use std::fs::OpenOptions;
use is_executable::is_executable;
use rustyline::{DefaultEditor };
use rustyline::error::ReadlineError;
//use rustyline::config::{Builder, CompletionType};

//use rustyline::highlight::Highlighter;
//use rustyline::hint::HistoryHinter;
//use rustyline::history::DefaultHistory;
use rustyline::{
    Cmd, ConditionalEventHandler, Event, EventContext,
    EventHandler, KeyEvent, RepeatCount, 
};


/*
fn get_first_rest(buffer: &str) -> (&str, &str) {
    let pos = match buffer.trim().find(char::is_whitespace) {
        Some(p) => p,
        None => buffer.len() ,
    };

    buffer.split_at(pos)
}
*/

#[derive (Debug)]
enum TokenType {
    SpStr, /* unquoted string */
    SqStr, /* single-quoted string */
    DqStr, /* double-quoted string */
    Space,
}
use TokenType::*;

#[derive(Debug)]
struct StateMachine {
    state: i32,
    tokens: Vec<(TokenType, String)>,
    args: Vec<String>,
    saw_bspace: bool, /* backspace */
}

impl StateMachine {
    fn new() -> Self {
        Self {
            state: 0,
            tokens: Vec::<(TokenType, String)>::new(),
            args: Vec::<String>::new(),
            saw_bspace: false,
        }
    }

    fn set_state(&mut self, state: i32, _ch: char) {
        self.state = state;
        //println!("{ch}: moving to {state}");
    }

    fn add_token(&mut self, token_type: TokenType, token: &mut String) {
        self.tokens.push( (token_type, token.clone()) );
        token.clear();
    }

    fn handle_space(&mut self, token: &mut String) {
        let ch = ' ';

        if self.saw_bspace  {
            self.handle_other(ch, token);
            return;
        }

        match self.state {
            0 => {
                self.set_state(1, ch);
            },
            1 => {
                self.set_state(1, ch);
            },
            2 => {
                token.push(ch);
                self.set_state(4, ch);
            },
            3 => {
                self.add_token(SpStr, token);
                self.set_state(1, ch);
                //println!("Added SpStr");
            },
            4 => {
                token.push(ch);
                self.set_state(4, ch);
            },
            5 => {
                token.push(ch);
                self.set_state(6, ch);
            },
            6 => {
                token.push(ch);
                self.set_state(6, ch);
            },
            _ => {
                eprintln!("Received space in unknown state: {}", self.state);
            },
        }
    }

    fn handle_squote(&mut self, token: &mut String) {
        let ch = '\'';

        if self.saw_bspace  {
            self.handle_other(ch, token);
            return;
        }

        match self.state {
            0 => {
                  self.set_state(2, ch);
            },
            1 => {
                self.add_token(Space, &mut "".to_string());
                self.set_state(2, ch);
            },
            2 => {
                self.set_state(0, ch);
            },
            3 => {
                self.add_token(SpStr, token);
                self.set_state(2, ch);
            },
            4 => {
                self.add_token(SqStr, token);
                self.set_state(0, ch);
            },
            5 => {
                token.push(ch);
                self.set_state(6, ch);
            },
            6 => {
                token.push(ch);
                self.set_state(6, ch);
            }
            _ => {
                eprintln!("Received single-quote in unknown state: {}", self.state);
            },
        }
    }

    fn is_bspace_special(&self, ch: char) -> bool {

        /* https://www.gnu.org/software/bash/manual/bash.html#Double-Quotes */
        ch == '$' ||
            ch == '`' ||
            ch == '"' ||
            ch == '\\'

    }

    fn handle_other_in_5_or_6(&mut self, ch: char, token: &mut String) {
        if self.saw_bspace {
            if self.is_bspace_special(ch) {
                token.push(ch);
                self.set_state(6, ch);
            } else {
                let ch_02 = '\\';
                token.push(ch_02);
                self.set_state(6, ch_02);
                token.push(ch);
                self.set_state(6, ch);
            }
        } else {
            token.push(ch);
            self.set_state(6, ch);
        }
    }

    fn handle_other(&mut self, ch: char, token: &mut String) {
        match self.state {
            0 => {
                token.push(ch);
                self.set_state(3, ch);
            },
            1 => {
                self.add_token(Space, &mut "".to_string());
                self.set_state(3, ch);
                token.push(ch);
            },
            2 => {
                token.push(ch);
                self.set_state(4, ch);
            },
            3 => {
                token.push(ch);
                self.set_state(3, ch);
            },
            4 => {
                token.push(ch);
                self.set_state(self.state, ch);
            },
            5 => self.handle_other_in_5_or_6(ch, token), 
            6 => self.handle_other_in_5_or_6(ch, token),
            _ => {
                println!("Unexpected: got {ch} in {}", self.state);
            },
        }
        self.saw_bspace_off();
    }

    fn handle_end_of_string(&mut self, token: &mut String) {
        match self.state {
            0 => {},
            1 => {},
            2 => {},
            3 => {
                self.add_token(SpStr, token);
            },
            4 => {
                eprintln!("Err: dropping partly single-quoted string: {}", token);
            },
            5 => {},
            6 => {
                eprintln!("Err: dropping partly double-quoted string: {}", token);
            },
            _ => {
                eprintln!("Received end-of-string in unknown state: {}", self.state);
            },
        }

        self.add_token(Space, &mut "".to_string());
    }

    fn handle_dquote(&mut self, token: &mut String) {
        let ch = '"';

        if self.saw_bspace  {
            self.handle_other(ch, token);
            return;
        }

        match self.state {
            0 => {
                self.set_state(5, ch);
            },
            1 => {
                self.add_token(Space, &mut "".to_string());
                self.set_state(5, ch);
            },
            2 => {
                token.push(ch);
                self.set_state(4, ch);
            },
            3 => {
                self.add_token(SpStr, token);
                self.set_state(5, ch);
            },
            4 => {
                token.push(ch);
                self.set_state(4, ch);
            },
            5 => {
                self.set_state(0, ch);
            },
            6 => {
                self.add_token(DqStr, token);
                self.set_state(0, ch);
            },
            _ => {
                eprintln!("Received double-quote in unknown state: {}", self.state);
            },
        }

    }

    fn saw_bspace_off(&mut self) {
        self.saw_bspace = false;
    }

    fn saw_bspace_on(&mut self) {
        self.saw_bspace = true;
    }

    fn handle_bspace(&mut self, token: &mut String) {
        let ch = '\\';

        match self.is_squoted_state() {
            true => self.handle_other(ch, token),
            false => {
                if self.saw_bspace {
                    self.handle_other(ch, token);
                } else {
                    self.set_state(self.state, ch);
                    self.saw_bspace_on();
                }
            },
        }
    }

    fn is_squoted_state (&mut self) -> bool {
        self.state == 2 ||
            self.state == 4
    }

    fn process_input(&mut self, rest: &str) {

        let mut token = String::with_capacity(15);

        //println!("rest: {rest}");

        for ch in rest.chars() {
            match ch {
                ' '  => self.handle_space(&mut token),
                '\'' => self.handle_squote(&mut token),
                '\"' => self.handle_dquote(&mut token),
                '\\' => self.handle_bspace(&mut token),
                _ => self.handle_other(ch, &mut token),
            }
        }

        /* On end of string */
        self.handle_end_of_string(&mut token);
        //println!("tokens: {:?}", self.tokens);

        self.generate_args();
    }

    fn generate_args(&mut self) {
        let mut arg = String::new();
        for token in &self.tokens {
            match token.0 {
                SpStr => arg.push_str(&token.1),
                SqStr => arg.push_str(&token.1),
                DqStr => arg.push_str(&token.1),
                Space => {
                    if !arg.is_empty() {
                        self.args.push(arg.clone());
                        arg.clear();
                    }
                },
            }
        }

        //println!("Args: {v:?}");
    }

    fn get_args(&self) -> &Vec<String> {
        &self.args
    }
}

fn add_args_and_redirect(cmd: &mut Command, input_vec: &Vec<String>) {
    let mut state = 0;
    let mut append = false;
    input_vec.iter().skip(1).for_each(|arg| {
        loop {
            match state {
                0 => {
                    if arg == ">" || arg == "1>" {
                        state = 1;
                    } else if arg == ">>" || arg == "1>>" {
                        state = 1;
                        append = true;
                    } else if arg == "2>" {
                        state = 2;
                    } else if arg == "2>>" {
                        state = 2;
                        append = true;
                    }else {
                        cmd.arg(arg); 
                    }
                },
                1 =>  {
                    state = 0;
                    let file = match OpenOptions::new()
                            .write(true)
                            .create(true)
                            .append(append)
                            .truncate(!append)
                            .open(arg)  {
                        Ok(f) => f,
                        Err(e) => {
                            println!("{e}");
                            break;
                        },
                    };
                    cmd.stdout(file);
                    append = false;
                },
                2 => {
                    state = 0;
                    let file = match OpenOptions::new()
                            .write(true)
                            .create(true)
                            .append(append)
                            .truncate(!append)
                            .open(arg)  {
                        Ok(f) => f,
                        Err(e) => {
                            println!("{e}");
                            break;
                        },
                    };
                    cmd.stderr(file);
                    append = false;
                },
                _ => {
                    println!("Unknown state!");
                    state = 0;
                }
            }

            break;
        }
    });
    if state == 1 {
        println!("Syntax error near unexpected token 'newline'!");
        return;
    }

}

fn process_cmdline(input_vec: &Vec<String>) {

    let Some(first) = input_vec.get(0) else { 
        return; /* v is empty */
    };

    let mut cmd = Command::new(first);

    add_args_and_redirect(&mut cmd, input_vec);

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

fn process_exit() {
    std::process::exit(0);
}

fn process_echo(input: &Vec<String>) {
    if input.len() <= 1 {
        return;
    }

    input.into_iter()
        .skip(1)
        .for_each(|arg| print!("{arg} "));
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
            && is_executable(dir_entry.path()) 
        });

    it
}

fn find_file_starts_with(file_name: &str) -> Option<fs::DirEntry> {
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
            dir_entry.file_name().to_string_lossy().starts_with(file_name)
            && is_executable(dir_entry.path()) 
        });

    it
}

fn process_type(input: &Vec<String>) {

    let Some(first) = input.get(1) else {
        /* No arguments were passed to type. */
        return;
    };

    if first == "exit" || first == "echo" || first == "type" {
        println!("{} is a shell builtin", first);
    } else {

        match find_file(first) {
            Some(entry) => println!("{first} is {}", entry.path().to_string_lossy()),
            None => println!("{}: not found", first),
        }
    }

}

struct TabEventHandler;
impl ConditionalEventHandler for TabEventHandler {
    fn handle(
            &self,
            _evt: &Event,
            _n: RepeatCount,
            _positive: bool,
            ctx: &EventContext,
        ) -> Option<Cmd> {

        let line = ctx.line();
        let mut iter = line.split_whitespace();
        let Some(last_word) = iter.last() else {
            return None;
        };
       
        if last_word == "ech" {
            Some(Cmd::Insert(1, "o ".to_string()))
        } else if last_word == "exi" {
            Some(Cmd::Insert(1, "t ".to_string()))
        } else {

            match find_file_starts_with(last_word) {
                Some(entry) => {
                    let mut full_file_name = entry
                        .file_name()
                        .to_string_lossy()
                        .into_owned();
                    full_file_name.push(' ');
                    let to_insert = full_file_name
                                        .strip_prefix(last_word)
                                        .unwrap(); 
                    Some(Cmd::Insert(0, to_insert.to_string()))
                },
                None => Some(Cmd::Insert(0, "\x07".to_string()))
            }

        }
    }
}
fn main() -> ExitCode {

    // Wait for user input


    let Ok(mut editor) = DefaultEditor::new() else {
        println!("Failed to create a rustyline editor.");
        return ExitCode::from(1);
    };
    editor.bind_sequence(KeyEvent::from('\t'), 
        EventHandler::Conditional(Box::new(TabEventHandler)));


    let prompt = "$ ";

    //let mut input = String::new();
    loop {


        /*
        print!("$ ");
        io::stdout().flush().unwrap();

        io::stdin().read_line(&mut input).unwrap();
        */

        let mut input = match editor.readline(prompt) {
            Ok(input) => input,
            Err(ReadlineError::Eof) =>{
                println!("Ctrl-D");
                break;
            },
            Err(ReadlineError::Interrupted) =>  {
                println!("Ctrl-C");
                break;
            },
            Err(err) => {
                println!("Error reading from stdin: {err}");
                break;
            }
        };


        let trimmed = input.trim();
        if trimmed.is_empty() {
            input.clear();
            continue;
        }

        let mut sm = StateMachine::new();
        sm.process_input(&trimmed);

        let input_vec = sm.get_args();

        let Some(first) = input_vec.get(0) else { 
            /* v is empty */
            input.clear();
            continue;
        };
        
        match first.as_str() {
            "exit" => process_exit(),
            // "echo" => process_echo(input_vec),
            "type" => process_type(input_vec),
            _ => process_cmdline(input_vec),
        }

        input.clear();
    }

    return ExitCode::from(1);
}
