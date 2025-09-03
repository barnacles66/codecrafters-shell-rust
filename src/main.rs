#![allow(unused_imports)]
#![allow(clippy::never_loop)]

use std::option::Option;
use std::process::{ExitCode, Command, Child};
use std::env;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use is_executable::is_executable;
use rustyline::{DefaultEditor, KeyCode, KeyEvent, Config};
use rustyline::error::ReadlineError;
use rustyline::{
    Cmd, ConditionalEventHandler, Event, EventContext,
    EventHandler, RepeatCount, Modifiers,
};
use rustyline::history::DefaultHistory;

use std::io::{Read, Write, pipe, PipeReader, PipeWriter};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[derive (Debug)]
enum TokenType {
    SpStr, /* unquoted string */
    SqStr, /* single-quoted string */
    DqStr, /* double-quoted string */
    Space,
    Pipe,
}
use TokenType::*;

#[derive(Debug, PartialEq, Copy, Clone)]
enum TokenizingState {
    Start,          /* 0, Haven't seen anything yet. */
    SawSpace,       /* 1, Saw one or more spaces */
    SingleQuoted,   /* 2, Saw a single quote */
    NotQuoted,      /* 3, Inside an unquoted string */
    SingleQuoted2,  /* 4, Inside a single-quoted string */
    DoubleQuoted,   /* 5, Saw a double quote */
    DoubleQuoted2   /* 6, Inside a double-quoted string */
}
use TokenizingState::*;

#[derive(Debug)]
struct ShellCommand {
    args: Vec<String>,
}

impl ShellCommand {
    fn new() -> Self {
        Self {
            args: Vec::<String>::new(),
        }
    }

    fn get_args(&mut self) -> &mut Vec<String> {
        &mut self.args
    }

    fn process_cmdline(&mut self, reader: Option<PipeReader>,
        writer: Option<PipeWriter>,
        my_shell: &mut MyShell) -> Option<Child> {

        let input_vec = self.get_args();

        let Some(first) = input_vec.first() else { 
            return None; /* v is empty */
        };
        let first = first.clone();

        let (opt_stdout, opt_stderr) 
            = add_args_and_redirect(input_vec);


        if first.as_str() == "exit" {
            process_exit(my_shell);
            return None;
        } 

        if first.as_str() == "type" {
            process_type(input_vec, writer, opt_stdout);
            return None;
        }

        if first.as_str() == "history" {
            process_history(input_vec, my_shell, writer, opt_stdout);
            return None;
        }

        if first.as_str() == "echo" {
            process_echo(input_vec, writer, opt_stdout);
            return None;
        }

        if first.as_str() == "pwd" {
            process_pwd(writer, opt_stdout);
            return None;
        }

        if first.as_str() == "cd" {
            process_cd(input_vec, writer, opt_stdout);
            return None;
        }

        let mut cmd = Command::new(&first);

        input_vec.iter().for_each(|arg| {cmd.arg(arg);} );

        /* TODO: Remove redirect related params from input_vec.
         * Return new stdout and stderr, if any.
         * Use the returned parameters for builtins also.
         * Use a bool vec called keep & vec.retain() to keep only 
         * the required args. see docs for vec.retain() for this.
         */

        match opt_stdout {
            Some(f) => {cmd.stdout(f);},
            None => {},
        }

        match opt_stderr {
            Some(f) => {cmd.stderr(f);},
            None => {},
        }

        match reader {
            Some(reader) => { cmd.stdin(reader); }, None => {}
        }

        match writer {
            Some(writer) => { cmd.stdout(writer); }, None => {}
        }

        let child = match cmd.spawn() {
            Ok(ch) => ch,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::NotFound {
                    println!("{}: command not found", first);
                } else {
                    println!("{e}");
                }
                return None;
            }
        };

        Some(child)
    }
}

#[derive(Debug)]
struct StateMachine {
    state: TokenizingState,
    tokens: Vec<(TokenType, String)>,
    shell_cmds: Vec<ShellCommand>,
    saw_bslash: bool, /* backslash */
}

impl StateMachine {
    fn new() -> Self {
        Self {
            state: Start,
            tokens: Vec::<(TokenType, String)>::new(),
            shell_cmds: Vec::<ShellCommand>::new(),
            saw_bslash: false,
        }
    }

    fn set_state(&mut self, state: TokenizingState, _ch: char) {
        self.state = state;
        //println!("{ch}: moving to {state}");
    }

    fn add_token(&mut self, token_type: TokenType, token: &mut String) {
        self.tokens.push( (token_type, token.clone()) );
        token.clear();
    }

    fn handle_pipe(&mut self, token: &mut String) {
        let ch = '|';
        match self.state {
            Start => {
                self.add_token(Pipe, token);
                self.set_state(SawSpace, ch);
            },
            SawSpace => {
                self.add_token(Space, &mut "".to_string());
                self.add_token(Pipe, &mut "|".to_string());
                self.set_state(SawSpace, ch);
            },
            SingleQuoted => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            SingleQuoted2 => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            NotQuoted => {
                self.add_token(SpStr, token);
                self.set_state(SawSpace, ch);
            },
            DoubleQuoted => {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            },
            DoubleQuoted2 => {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            },
        }
    }

    fn handle_space(&mut self, token: &mut String) {
        let ch = ' ';

        if self.saw_bslash  {
            self.handle_other(ch, token);
            return;
        }

        match self.state {
            Start => {
                self.set_state(SawSpace, ch);
            },
            SawSpace => {
                self.set_state(SawSpace, ch);
            },
            SingleQuoted => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            NotQuoted => {
                self.add_token(SpStr, token);
                self.set_state(SawSpace, ch);
                //println!("Added SpStr");
            },
            SingleQuoted2 => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            DoubleQuoted => {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            },
            DoubleQuoted2 => {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            }
        }
    }

    fn handle_squote(&mut self, token: &mut String) {
        let ch = '\'';

        if self.saw_bslash  {
            self.handle_other(ch, token);
            return;
        }

        match self.state {
            Start => {
                  self.set_state(SingleQuoted, ch);
            },
            SawSpace => {
                self.add_token(Space, &mut "".to_string());
                self.set_state(SingleQuoted, ch);
            },
            SingleQuoted => {
                self.set_state(Start, ch);
            },
            NotQuoted => {
                self.add_token(SpStr, token);
                self.set_state(SingleQuoted, ch);
            },
            SingleQuoted2 => {
                self.add_token(SqStr, token);
                self.set_state(Start, ch);
            },
            DoubleQuoted => {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            },
            DoubleQuoted2 => {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            }
        }
    }

    fn is_bslash_special(&self, ch: char) -> bool {

        /* https://www.gnu.org/software/bash/manual/bash.html#Double-Quotes */
        ch == '$' ||
            ch == '`' ||
            ch == '"' ||
            ch == '\\'

    }

    fn handle_other_in_5_or_6(&mut self, ch: char, token: &mut String) {
        if self.saw_bslash {
            if self.is_bslash_special(ch) {
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            } else {
                let ch_02 = '\\';
                token.push(ch_02);
                self.set_state(DoubleQuoted2, ch_02);
                token.push(ch);
                self.set_state(DoubleQuoted2, ch);
            }
        } else {
            token.push(ch);
            self.set_state(DoubleQuoted2, ch);
        }
    }

    fn handle_other(&mut self, ch: char, token: &mut String) {
        match self.state {
            Start => {
                token.push(ch);
                self.set_state(NotQuoted, ch);
            },
            SawSpace => {
                self.add_token(Space, &mut "".to_string());
                self.set_state(NotQuoted, ch);
                token.push(ch);
            },
            SingleQuoted => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            NotQuoted => {
                token.push(ch);
                self.set_state(NotQuoted, ch);
            },
            SingleQuoted2 => {
                token.push(ch);
                self.set_state(self.state, ch);
            },
            DoubleQuoted => self.handle_other_in_5_or_6(ch, token), 
            DoubleQuoted2 => self.handle_other_in_5_or_6(ch, token),
        }
        self.saw_bslash_off();
    }

    fn handle_end_of_string(&mut self, token: &mut String) {
        match self.state {
            Start => {},
            SawSpace => {},
            SingleQuoted => {},
            NotQuoted => {
                self.add_token(SpStr, token);
            },
            SingleQuoted2 => {
                eprintln!("Err: dropping partly single-quoted string: {}", token);
            },
            DoubleQuoted => {},
            DoubleQuoted2 => {
                eprintln!("Err: dropping partly double-quoted string: {}", token);
            },
        }

        self.add_token(Space, &mut "".to_string());
    }

    fn handle_dquote(&mut self, token: &mut String) {
        let ch = '"';

        if self.saw_bslash  {
            self.handle_other(ch, token);
            return;
        }

        match self.state {
            Start => {
                self.set_state(DoubleQuoted, ch);
            },
            SawSpace => {
                self.add_token(Space, &mut "".to_string());
                self.set_state(DoubleQuoted, ch);
            },
            SingleQuoted => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            NotQuoted => {
                self.add_token(SpStr, token);
                self.set_state(DoubleQuoted, ch);
            },
            SingleQuoted2 => {
                token.push(ch);
                self.set_state(SingleQuoted2, ch);
            },
            DoubleQuoted => {
                self.set_state(Start, ch);
            },
            DoubleQuoted2 => {
                self.add_token(DqStr, token);
                self.set_state(Start, ch);
            },
        }

    }

    fn saw_bslash_off(&mut self) {
        self.saw_bslash = false;
    }

    fn saw_bslash_on(&mut self) {
        self.saw_bslash = true;
    }

    fn handle_bslash(&mut self, token: &mut String) {
        let ch = '\\';

        match self.is_squoted_state() {
            true => self.handle_other(ch, token),
            false => {
                if self.saw_bslash {
                    self.handle_other(ch, token);
                } else {
                    self.set_state(self.state, ch);
                    self.saw_bslash_on();
                }
            },
        }
    }

    fn is_squoted_state (&mut self) -> bool {
        self.state == SingleQuoted ||
            self.state == SingleQuoted2 
    }

    /* main() function */
    fn process_input(&mut self, cmd_line: &str) {

        let mut token = String::with_capacity(15);

        //println!("rest: {rest}");

        for ch in cmd_line.chars() {
            match ch {
                ' '  => self.handle_space(&mut token),
                '\'' => self.handle_squote(&mut token),
                '\"' => self.handle_dquote(&mut token),
                '\\' => self.handle_bslash(&mut token),
                '|' => self.handle_pipe(&mut token),
                _ => self.handle_other(ch, &mut token),
            }
        }

        /* On end of string */
        self.handle_end_of_string(&mut token);
        //println!("tokens: {:?}", self.tokens);

        self.generate_cmds();
    }

    fn generate_cmds(&mut self) {
        let mut shell_cmd = ShellCommand::new();
        let mut arg = String::new();
        for token in &self.tokens {
            match token.0 {
                SpStr => arg.push_str(&token.1),
                SqStr => arg.push_str(&token.1),
                DqStr => arg.push_str(&token.1),
                Space => {
                    if !arg.is_empty() {
                        shell_cmd.args.push(arg.clone());
                        arg.clear();
                    }
                },
                Pipe => {
                    if !arg.is_empty() {
                        shell_cmd.args.push(arg.clone());
                        arg.clear();
                    }

                    self.shell_cmds.push(shell_cmd);
                    shell_cmd = ShellCommand::new(); 
                }
            }
        }
        self.shell_cmds.push(shell_cmd);

        //println!("Args: {v:?}");
    }

    fn get_shell_cmds(&mut self) -> &mut Vec<ShellCommand> {
        &mut self.shell_cmds
    }
}
/*
fn add_args_and_redirect(cmd: &mut Command, input_vec: &mut [String]) {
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
    }

}
*/

fn add_args_and_redirect(input_vec: &mut Vec<String>)
 -> (Option::<File>, Option::<File>){
    let mut state = 0;
    let mut append = false;
    let mut keep = vec![false; input_vec.len()]; 

    let mut stdout_file = Option::<File>::None;
    let mut stderr_file = Option::<File>::None;
    for arg_and_keep_val in input_vec.iter().zip(keep.iter_mut()).skip(1) {
        let (arg, keep_val) = arg_and_keep_val;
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
                        *keep_val = true;
                        // cmd.arg(arg); 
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

                    stdout_file = Some(file);
                    //cmd.stdout(file);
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
                    stderr_file = Some(file);
                    //cmd.stderr(file);
                    append = false;
                },
                _ => {
                    println!("Unknown state!");
                    state = 0;
                }
            }

            break;
        }
    }

    let mut keep_iter = keep.iter();
    input_vec.retain(|_| *keep_iter.next().unwrap());

    if state == 1 {
        println!("Syntax error near unexpected token 'newline'!");
    }

    (stdout_file, stderr_file)

}

fn process_exit(my_shell: &mut MyShell) {
    my_shell.on_exit();
    std::process::exit(0);
}

fn process_echo(input_vec: &[String], opt_writer: Option<PipeWriter>,
    opt_stdout: Option<File>) {
    if input_vec.is_empty() {
        return;
    }

    let mut msg = input_vec.iter()
        .fold(String::new(), |a, c| a + &c + " ");
    msg.pop(); /* Last space */
    msg.push('\n');
    print_msg(msg, opt_writer, opt_stdout);
}

fn find_exe(file_name: &str) -> Option<fs::DirEntry> {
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

fn print_msg(msg: String, opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {
    if let Some(mut f) = opt_stdout {
        f.write_all(msg.as_bytes());
        return;
    }

    match opt_writer {
        Some(mut writer) => { let _ = writer.write(msg.as_bytes()); },
        None => { print!("{}", msg); }
    }
}

fn process_type(input: &[String], opt_writer: Option<PipeWriter>,
    opt_stdout: Option<File>) {

    let Some(first) = input.get(0) else {
        /* No arguments were passed to type. */
        return;
    };

    let builtins = ["exit", "echo", "type", "pwd", "cd", "history"];
    let msg = match builtins.iter().any(|cmd| first == cmd) {
        true =>  format!("{} is a shell builtin\n", first),
        false => {
            match find_exe(first) {
                Some(entry) => format!("{first} is {}\n", entry.path().to_string_lossy()),
                None => format!("{}: not found\n", first),
            }
        }
    };


    print_msg(msg, opt_writer, opt_stdout);
}

fn process_history_list_all(my_shell: &mut MyShell, 
    opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {

    let history = my_shell.editor.history();
    let msg = history
                .iter()
                .enumerate()
                .map(|(i, cmd)| (i+1, cmd))
                .map(|(i, cmd)| format!("    {i}  {cmd}\n"))
                .fold(String::new(), |a,c| a + &c);
    print_msg(msg, opt_writer, opt_stdout);

}

fn process_history_list_n(my_shell: &mut MyShell,
    opt_writer: Option<PipeWriter>, opt_stdout: Option<File>,
    n_cmds: usize) {

    let history = my_shell.editor.history();
    let full = history
                .iter()
                .enumerate()
                .map(|(i, cmd)| (i+1, cmd))
                .map(|(i, cmd)| format!("    {i}  {cmd}\n"))
                .collect::<Vec<String>>();
    let msg = full
            .iter()
            .rev()
            .take(n_cmds)
            .rev()
            .fold(String::new(), |a, c| a + &c);
    print_msg(msg, opt_writer, opt_stdout);

}

fn process_history_load(input_vec: &Vec<String>, my_shell: &mut MyShell) {
    let Some(history_file) = input_vec.get(1) else {
        return;
    };

    let _ = my_shell.editor.load_history(history_file);
}

fn process_history_write_02(history_file: &String, my_shell: &mut MyShell) {
    let history = my_shell.editor.history();
    let Ok(mut f) = File::create(history_file) else {
        println!("Failed to create history file!");
        return;
    };

    let mut n_written = 0;
    for cmd in history {
        let entry = format!("{cmd}\n");
        let Ok(_) = f.write_all(entry.as_bytes()) else {
            break;
        };
        n_written += 1;
    }
    my_shell.n_cmds_written = n_written;
    match f.flush() {
        Ok(_) => (),
        Err(e) => {eprintln!("Failed to flush contents to history file: {e}");}
    }

}

fn process_history_write(input_vec: &Vec<String>, my_shell: &mut MyShell) {

    let Some(history_file) = input_vec.get(1) else {
        return;
    };
    process_history_write_02(&history_file, my_shell);

}

fn process_history_append(input_vec: &Vec<String>, my_shell: &mut MyShell) {
    let history = my_shell.editor.history();
    let Some(history_file) = input_vec.get(1) else {
        return;
    };

    let Ok(mut f) = OpenOptions::new().append(true).open(history_file) else {
        println!("Failed to open history file in append mode!");
        return;
    };

    let history = history
                     .iter()
                     .skip(my_shell.n_cmds_written);
    let mut n_written = 0;
    for cmd in history {
        let entry = format!("{cmd}\n");
        let Ok(_) = f.write_all(entry.as_bytes()) else {
            break;
        };
        n_written += 1;
    }
    my_shell.n_cmds_written += n_written;

    match f.flush() {
        Ok(_) => (),
        Err(e) => {eprintln!("Failed to flush contents to history file: {e}");}
    }
}

fn process_history(input_vec: &Vec<String>, my_shell: &mut MyShell, 
    opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {

    let cmd_type; /* 0: list all, 1: list last n, 2: load, 3: write, 4: append*/
    let mut n_cmds = 0;

    loop {
        let Some(first_arg) = input_vec.get(0) else {
            cmd_type = 0;
            break;
        };

        if let Ok(n) = first_arg.parse::<usize>() {
            n_cmds = n;
            cmd_type = 1;
        } else if first_arg == "-r" {
            cmd_type = 2;
        } else if first_arg == "-w" {
            cmd_type = 3;
        } else if first_arg == "-a" {
            cmd_type = 4;
        } else {
            cmd_type = 0;
        }

        break;
    }

    if 0 == cmd_type {
        process_history_list_all(my_shell, opt_writer, opt_stdout);
    } else if 1 == cmd_type {
        process_history_list_n(my_shell, opt_writer, opt_stdout, n_cmds);
    } else if 2 == cmd_type {
        process_history_load(input_vec, my_shell);
    } else if 3 == cmd_type {
        process_history_write(input_vec, my_shell);
    } else if 4 == cmd_type {
        process_history_append(input_vec, my_shell);
    }
}

fn process_pwd(opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {
    let path = match env::current_dir() {
        Ok(path) => path,
        Err(e) => {
            eprintln!("Failed to get current dir: {e}");
            return;
        },
    };

    let msg = format!("{}\n", path.display());

    print_msg(msg, opt_writer, opt_stdout);
}

fn process_cd(input: &[String], opt_writer: Option<PipeWriter>,
    opt_stdout: Option<File>) {
    let Some(new_dir) = input.get(0) else {
        /* No arguments were passed to type. */
        return;
    };

    let mut new_dir = new_dir.clone();
    if new_dir == "~" {
        let Some(home) = env::home_dir() else {
            let msg = String::from("cd: ~: Failed to get home directory\n");
            print_msg(msg, opt_writer, opt_stdout);
            return;
        };
        new_dir = home.to_string_lossy().into_owned();
    }

    let res = env::set_current_dir(&new_dir);

    let mut msg = String::new();
    match res {
        Ok(_) => (),
        Err(e) => {
             if e.kind() == std::io::ErrorKind::NotFound {
                 msg = format!("cd: {}: No such file or directory\n", new_dir)
             } else {
                 msg = format!("cd: {}: {}\n", new_dir, e);
             }
        }
    }
    if msg.is_empty() {
        return;
    }

    print_msg(msg, opt_writer, opt_stdout);
}


struct TabEventHandler {
    exe_db: Vec<String>,
}

impl TabEventHandler {
    fn new() -> Self {
        Self {
            exe_db: TabEventHandler::build_path_db(),
        }
    }

    fn build_path_db() -> Vec<String> {
        let path_value = match env::var("PATH") {
            Ok(value) => value,
            Err(e) => {
                println!("Failed to get $PATH: {e}");
                "".to_string()
            },
        };

        //let start_time = Instant::now();
        //println!("No. of dirs in PATH: {}", path_value.split(":").count());

        let db = path_value.split(":")
                    .take(7)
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
                    .collect::<Vec::<String>>();

        //println!("Elapsed time: {} millis", start_time.elapsed().as_millis());

        //println!("Db: {db:?}");
        //println!("Db size: {}", db.len());
         db
    }

    fn find_all_files_with_prefix (&self, prefix: &str) -> Vec<&String> {
        //println!("");
        let mut matches = self.exe_db.iter()
            .filter(|file_name| file_name.starts_with(prefix) )
            .collect::<Vec<&String>>();

        matches.sort();
        matches.dedup();

        matches
    }

    fn common_prefix(matches: &Vec<&String>) -> String {
        let Some(prefix) = matches.first() else {
            return String::new();
        };
        //println!("prefix: {}", prefix);

        for i in (0..=prefix.len()).rev() {
            let common = prefix.get(0..i).unwrap();
            //println!("i: {i}, common: {common}");
            let found = matches.iter()
                            .all(|s| s.starts_with(common));
            if found {
                return common.to_string();
            }
        }

        String::new()
    }

    fn get_key_code(evt: &Event) -> Option<KeyCode> {

        let Event::KeySeq(kseq) = evt else {
            return None;
        };

        let key_event = kseq.first()?;

        let key_code = key_event.0;

        Some(key_code)
    }

    fn get_last_word(ctx: &EventContext) -> Option<String> {
        let line = ctx.line();
        let iter = line.split_whitespace();
        let last_word = iter.last()?;

        let last_word = last_word.to_string();

        Some(last_word)
    }

    fn handle_cmd_completion(&self, last_word: &str, 
        not_first_tab: bool) -> Option<Cmd> {

        let matches = self.find_all_files_with_prefix(last_word);

        match matches.len() {
            0 => Some(Cmd::Insert(0, "\x07".to_string())),
            1 => {
                let mut to_insert = matches
                    .first()
                    .unwrap()
                    .strip_prefix(last_word)
                    .unwrap()
                    .to_string();
                to_insert.push(' ');

                Some(Cmd::Insert(0, to_insert))
            },
            _ => {
                let common = TabEventHandler::common_prefix(&matches);

                let to_insert = common.strip_prefix(last_word)
                                        .unwrap()
                                        .to_string();
                if !to_insert.is_empty() {
                    return Some(Cmd::Insert(0, to_insert));
                }

                if not_first_tab {
                    let all_matches = matches.iter()
                            .fold("".to_string(), |acc, x|  acc + "  " + x);
                    println!();
                    println!("{}", all_matches.trim_start());
                    return Some(Cmd::Repaint);
                } 

                Some(Cmd::Insert(0, '\x07'.to_string()))
            }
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

        let key_code = TabEventHandler::get_key_code(evt)?;

        if key_code != KeyCode::Tab {
            return None;
        } 

        let mut last_word = TabEventHandler::get_last_word(ctx)?; 

        let not_first_tab = last_word.ends_with("\x07");

        //Remove all BELL characters that we have 
        //inserted using Cmd::Insert() previously!
        last_word.retain(|c| c != '\x07'); 

        let last_word = last_word.trim_end_matches("\x07");
       
        if last_word == "ech" {
            Some(Cmd::Insert(1, "o ".to_string()))
        } else if last_word == "exi" {
            Some(Cmd::Insert(1, "t ".to_string()))
        } else {
            self.handle_cmd_completion(last_word, not_first_tab)
        }
    }
}

fn process_shell_cmds(shell_cmds: &mut Vec<ShellCommand>, my_shell: &mut MyShell) {
        let mut children = Vec::<Option<Child>>::new();
        let mut shell_cmd;
        let mut opt_child;
        let (mut prev_pipe_reader, mut prev_pipe_writer);
        let mut next_pipe_writer = Option::<PipeWriter>::None; 

        for i in (0..shell_cmds.len()).rev() {
            (prev_pipe_reader, prev_pipe_writer) = match i {
                0 => { (None, None)},
                _ => {
                    let (pipe_reader, pipe_writer) = match pipe() {
                        Ok((reader, writer)) => (reader, writer),
                        Err(e) => {
                            println!("Failed to create a pipe: {e}");
                            break;
                        }
                    };
                    (Some(pipe_reader), Some(pipe_writer))
                },
            };

            shell_cmd = shell_cmds.get_mut(i).unwrap();
            opt_child = shell_cmd.process_cmdline
                                        (prev_pipe_reader, 
                                         next_pipe_writer,
                                         my_shell);
            children.push(opt_child);
            next_pipe_writer = prev_pipe_writer;
        }

        while let Some(opt_child) = children.pop() {
            match opt_child {
                Some(mut child) => {
                    match child.wait() { 
                        Ok(_) => (), Err(e) => { println!("{e}"); }, 
                    }
                },
                None => {},
            }
        }
}

struct MyShell {
    editor: DefaultEditor,
    n_cmds_written: usize,
    history_file_name: String,
}

impl MyShell {
    fn on_exit(&mut self) {
        if !self.history_file_name.is_empty() {
            let hfile = self.history_file_name.clone();
            process_history_write_02(&hfile, self);
        }
    }
}

fn main() -> ExitCode {

    let config = Config::builder()
        .history_ignore_dups(false)
        .unwrap()
        .build();

    let Ok(mut editor) = DefaultEditor::with_config(config) else {
        println!("Failed to create a rustyline editor.");
        return ExitCode::from(1);
    };


    editor.bind_sequence(KeyEvent::from('\t'), 
        EventHandler::Conditional(Box::new(TabEventHandler::new())));

    let history_file_name;
    match env::var("HISTFILE") {
        Ok(file_name) => {
            history_file_name = file_name;
            match editor.load_history(&history_file_name) {
                Ok(_) => (),
                Err(e) => {
                    println!("Failed to load history from {history_file_name}: {e}");
                },
            }
        },
        Err(_) => {
            history_file_name = String::new();
        },
    }

    let mut my_shell = MyShell {
        editor,
        n_cmds_written: 0,
        history_file_name,
    };

    let prompt = "$ ";
    loop {
        let mut input = match my_shell.editor.readline(prompt) {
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
        let _ = my_shell.editor.add_history_entry(trimmed); 

        let mut sm = StateMachine::new();
        sm.process_input(trimmed);
        let shell_cmds = sm.get_shell_cmds();

        process_shell_cmds(shell_cmds, &mut my_shell);

        input.clear();
    }

    my_shell.on_exit();

    ExitCode::from(1)
}
