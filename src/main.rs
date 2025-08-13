#[allow(unused_imports)]
use std::io::{self, Write};
use std::process::{ExitCode, Command};
use std::env;
use std::fs;
use std::fs::OpenOptions;
use is_executable::is_executable;
use rustyline::{DefaultEditor, Editor, KeyCode, ExternalPrinter};
use rustyline::error::ReadlineError;
use lazy_static;
//use rustyline::config::{Builder, CompletionType};

//use rustyline::highlight::Highlighter;
//use rustyline::hint::HistoryHinter;
//use rustyline::history::DefaultHistory;
use rustyline::{
    Cmd, ConditionalEventHandler, Event, EventContext,
    EventHandler, RepeatCount, 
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

fn build_path_db() -> Vec<String> {
    let path_value = match env::var("PATH") {
        Ok(value) => value,
        Err(e) => {
            println!("Failed to get $PATH: {e}");
            "".to_string()
        },
    };

    // let path_string = path_value .split(":") .take(3) .fold(String::new(), |acc, x| acc + " " + x);
    // println!("Path-string: {path_string}");

    //let path_vec = path_value.split(":").take(3).map(|x| x.to_string()).collect::<Vec<String>>();

    //println!("{path_vec:?}");

    let db = path_value.split(":")
        .map(fs::read_dir)
        .filter_map(|res| res.ok())
        .flatten()
        .filter_map(|res| res.ok())
        .filter(|dir_entry| 
            match dir_entry.metadata() {
                Ok(m) => !m.is_dir(),
                Err(_) => false,
            })
        .filter(|dir_entry| is_executable(dir_entry.path()))
        .map(|dir_entry| dir_entry
            .file_name()
            .to_string_lossy()
            .into_owned())
        .collect::<Vec<String>>();

    //println!("{db:?}");

    /*
    db.sort();
    db.dedup();
    */

    db
    /*
        .find(|dir_entry| {
            dir_entry.file_name().to_string_lossy().starts_with(file_name)
            && is_executable(dir_entry.path()) 
        });
    */


}

fn find_all_files_with_prefix<'a> (db: &'a Vec<String>, prefix: &str) -> Vec<&'a String> {
    //println!("");
    let mut matches = db.iter()
        .filter(|file_name| file_name.starts_with(prefix) )
        .collect::<Vec<&String>>();

    matches.sort();

    matches
}

fn find_file_starts_with<'a> (db: &'a Vec<String>, prefix: &str) -> Option<&'a String> {
    db.iter()
        .find(|file_name| file_name.starts_with(prefix))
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

struct TabEventHandler {
    exe_db: Vec<String>,
}

impl TabEventHandler {
    fn new() -> Self {
        Self {
            exe_db: build_path_db(),
        }
    }
}

impl ConditionalEventHandler for TabEventHandler {
    fn handle(
            &self,
            evt: &Event,
            _n: RepeatCount,
            _positive: bool,
            ctx: &EventContext,
        ) -> Option<Cmd> {


        let Event::KeySeq(kseq) = evt else {
            return None;
        };

        let Some(key_event) = kseq.get(0) else {
            return None;
        };

        let key_code = key_event.0;
        if key_code != KeyCode::Tab {
            // println!("Key-code: {key_code:?}");
            return None;
        } 


        let line = ctx.line();
        let iter = line.split_whitespace();
        let Some(last_word) = iter.last() else {
            return None;
        };

        let mut last_word = last_word.to_string();

        let not_first_tab = last_word.ends_with("\x07");

        //Remove all BELL characters that we have inserted!
        last_word.retain(|c| c != '\x07'); 

        let last_word = last_word.trim_end_matches("\x07");
        //println!("last_word: {:?}", last_word);
       
        if last_word == "ech" {
            Some(Cmd::Insert(1, "o ".to_string()))
        } else if last_word == "exi" {
            Some(Cmd::Insert(1, "t ".to_string()))
        } else {

            let matches = find_all_files_with_prefix(&self.exe_db, last_word);
            match matches.len() {
                0 => {
                    Some(Cmd::Insert(0, "\x07".to_string()))
                },
                1 => {
                    let mut to_insert = matches
                        .get(0)
                        .unwrap()
                        .strip_prefix(last_word)
                        .unwrap()
                        .to_string();
                    to_insert.push(' ');

                    Some(Cmd::Insert(0, to_insert))
                },
                _ => {
                    if not_first_tab {

    let path_value = match env::var("PATH") {
        Ok(value) => value,
        Err(e) => {
            println!("Failed to get $PATH: {e}");
            "".to_string()
        },
    };
    /*
    let mut debug_cmd = Vec::<String>::new();
    debug_cmd.push("ls".to_string());
    debug_cmd.push("-U".to_string());
    path_value.split(":")
        .take(3)
        .for_each(|path_dir| debug_cmd.push(path_dir.to_string()));
    //println!("debug-cmd: {debug_cmd:?}");
    //process_cmdline(&debug_cmd);
    */

                        let all_matches = matches.iter()
                                .fold("".to_string(), |acc, x|  acc + "  " + x);
                        println!("");
                        println!("{}", all_matches.trim_start());
                        Some(Cmd::Repaint)
                    } else {
                        Some(Cmd::Insert(0, '\x07'.to_string()))
                    }
                }
            }

        }
    }
}
fn main() -> ExitCode {

    // Wait for user input

//    println!("{}", '\x07');

    let Ok(mut editor) = DefaultEditor::new() else {
        println!("Failed to create a rustyline editor.");
        return ExitCode::from(1);
    };

    /*
    let mut ext_printer = match editor.create_external_printer() {
        Ok(printer) => printer,
        Err(e) => {
            println!("Error creating printer: {e}");
            return ExitCode::from(1);
        }
    };
    ext_printer.print("Hello there!".to_string());
    */

    //Event
    editor.bind_sequence(Event::Any, 
        EventHandler::Conditional(Box::new(TabEventHandler::new())));
    /*
    editor.bind_sequence(KeyEvent::from('\t'), 
        EventHandler::Conditional(Box::new(TabEventHandler::new())));
    */
    /*
    editor.bind_sequence(
        Event::KeySeq(vec![KeyEvent::from('x'), KeyEvent::from('t')]), 
        EventHandler::Simple(Cmd::Suspend));
    */
    //bind a sequence of 2 tabs. see custom bindings example for how to do that.

    //println!("Editor: {editor:?}");

    let prompt = "$ ";

    //let mut input = String::new();
    loop {

        //println!("Entering readline");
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

        input.retain(|c| c != '\x07');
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
