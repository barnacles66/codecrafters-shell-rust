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
    EventHandler, RepeatCount, 
};

use std::io::{Write, pipe, PipeReader, PipeWriter};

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

    fn get_args(&self) -> &Vec<String> {
        &self.args
    }

    fn get_mut_args(&mut self) -> &mut Vec<String> {
        &mut self.args
    }

    fn handle_builtins(&self,
        first: &str,
        writer: Option<PipeWriter>,
        opt_stdout: Option<File>,
        my_shell: &mut MyShell)  {

        match first {
            "exit" => self.process_exit(my_shell),
            "type" => self.process_type(writer, opt_stdout),
            "history" => self.process_history(my_shell, writer, opt_stdout),
            "echo" => self.process_echo(writer, opt_stdout),
            "pwd" => self.process_pwd(writer, opt_stdout),
            "cd" => self.process_cd(writer, opt_stdout),
            _ => {
                panic!();
            }
        }

    }

    fn is_builtin(&self, first: &String) -> bool {
        let builtins = ["exit", "echo", "type", "pwd", "cd", "history"];

        builtins.iter().any(|cmd| first == *cmd) 
    }

    fn process_cmdline(mut self, reader: Option<PipeReader>,
        writer: Option<PipeWriter>,
        my_shell: &mut MyShell) -> Option<Child> {

        if self.get_args().is_empty() {
            return None;
        }

        let (opt_stdout, opt_stderr) = self.handle_redirect();

        let Some(first) = self.get_args().first() else { 
            return None; /* v is empty */
        };

        if self.is_builtin(first) {
            self.handle_builtins(first, writer, opt_stdout, my_shell); 
            return None;
        }

        let mut cmd = Command::new(first);

        let input_vec = self.get_args();
        input_vec.iter().skip(1).for_each(|arg| {cmd.arg(arg);} );

        match opt_stdout {
            Some(f) => {cmd.stdout(f);},
            None => {
                if let Some(writer) = writer {
                    cmd.stdout(writer);
                }
            },
        }

        if let Some(f) = opt_stderr {
            cmd.stderr(f);
        }

        if let Some(reader) = reader {
            cmd.stdin(reader); 
        }

        let child = match cmd.spawn() {
            Ok(ch) => ch,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::NotFound {
                    println!("{first}: command not found");
                } else {
                    println!("{first}: {e}");
                }
                return None;
            }
        };

        Some(child)
    }

    fn handle_redirect(&mut self) -> (Option::<File>, Option::<File>){
        let input_vec = self.get_args();
        if input_vec.is_empty() {
            return (None, None);
        }

        let mut state = 0;
        let mut append = false;
        let mut keep = vec![false; input_vec.len()]; keep[0] = true;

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
                                eprintln!("{arg}: {e}");
                                break;
                            },
                        };

                        stdout_file = Some(file);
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
                                eprintln!("{arg}: {e}");
                                break;
                            },
                        };
                        stderr_file = Some(file);
                        append = false;
                    },
                    _ => {
                        eprintln!("{state}: Unknown state!");
                        state = 0;
                    }
                }

                break;
            }
        }

        let mut keep_iter = keep.iter();
        self.get_mut_args().retain(|_| *keep_iter.next().unwrap());

        if state == 1 {
            eprintln!("Syntax error near unexpected token 'newline'!");
        }

        (stdout_file, stderr_file)
    }

    fn process_exit(&self, my_shell: &mut MyShell) {
        my_shell.on_exit();
        std::process::exit(0);
    }

    fn process_echo(&self, opt_writer: Option<PipeWriter>,
        opt_stdout: Option<File>) {

        let input_vec = self.get_args();
        if input_vec.len() < 2 {
            return;
        }

        let mut msg = input_vec.iter()
            .skip(1)
            .fold(String::new(), |a, c| a + c + " ");
        msg.pop(); /* Last space */
        msg.push('\n');
        self.print_msg(msg, opt_writer, opt_stdout);
    }

    fn print_msg(&self, msg: String, opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {

        if let Some(mut f) = opt_stdout {
            if let Err(e) = f.write_all(msg.as_bytes()) {
                eprintln!("Failed to write msg from a builtin: {e}");
            }
            return;
        }

        match opt_writer {
            Some(mut writer) => { 
                if let Err(e) = writer.write(msg.as_bytes()) {
                    eprintln!("Failed to write msg to pipe: {e}");
                }
            },
            None => { print!("{}", msg); }
        }
    }

    fn find_exe(&self, file_name: &str) -> Option<fs::DirEntry> {
        let path_value = match env::var("PATH") {
            Ok(value) => value,
            Err(e) => {
                eprintln!("Failed to get $PATH: {e}");
                return None;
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

    fn process_type(&self, opt_writer: Option<PipeWriter>,
        opt_stdout: Option<File>) {
        let input_vec = self.get_args();

        let Some(first) = input_vec.get(1) else {
            /* No arguments were passed to type. */
            return;
        };

        let msg = match self.is_builtin(first) {
            true =>  format!("{} is a shell builtin\n", first),
            false => {
                match self.find_exe(first) {
                    Some(entry) => format!("{first} is {}\n", entry.path().to_string_lossy()),
                    None => format!("{}: not found\n", first),
                }
            }
        };

        self.print_msg(msg, opt_writer, opt_stdout);
    }

    fn process_history_list_all(&self, my_shell: &mut MyShell, 
        opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {

        let history = my_shell.editor.history();
        let msg = history
                    .iter()
                    .enumerate()
                    .map(|(i, cmd)| (i+1, cmd))
                    .map(|(i, cmd)| format!("    {i}  {cmd}\n"))
                    .fold(String::new(), |a,c| a + &c);
        self.print_msg(msg, opt_writer, opt_stdout);

    }

    fn process_history_list_n(&self, my_shell: &mut MyShell,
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
                .fold(String::new(), |a, c| a + c);
        self.print_msg(msg, opt_writer, opt_stdout);

    }

    fn process_history_load(&self, input_vec: &[String], my_shell: &mut MyShell) {
        let Some(history_file) = input_vec.get(2) else {
            return;
        };

        if let Err(e) = my_shell.editor.load_history(history_file) {
            eprintln!("Failed to load history to the editor: {e}");
        }
    }

    fn process_history_write(&self, input_vec: &[String], my_shell: &mut MyShell) {

        let Some(history_file) = input_vec.get(2) else {
            return;
        };
        process_history_write_02(history_file, 0, false, my_shell);

    }

    fn process_history_append(&self, input_vec: &[String], my_shell: &mut MyShell) {
        //let history = my_shell.editor.history();
        let Some(history_file) = input_vec.get(2) else {
            return;
        };

        process_history_write_02(history_file, my_shell.n_cmds_written, true, my_shell);
        /*
        let Ok(mut f) = OpenOptions::new().append(true).open(history_file) else {
            eprintln!("{history_file}: Failed to open history file in append mode!");
            return;
        };

        let mut n_written = 0;
        let res = history
                    .iter()
                    .skip(my_shell.n_cmds_written)
                    .map(|cmd| format!("{cmd}\n"))
                    .try_for_each(|entry| {
                        let res = f.write_all(entry.as_bytes());
                        if res.is_ok() {
                            n_written += 1;
                        }
                        res
                    });
        if let Err(e) = res {
            eprintln!("Failed to append all entries to history file: {e}");
        }
        my_shell.n_cmds_written += n_written;


        if let Err(e) = f.flush() {
            eprintln!("{history_file}: Failed to flush contents to history file: {e}");
        };
        */
    }

    fn process_history(&self, my_shell: &mut MyShell, 
        opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {

        let input_vec = self.get_args();

        let cmd_type; /* 0: list all, 1: list last n, 2: load, 3: write, 4: append*/
        let mut n_cmds = 0;

        loop {
            let Some(first_arg) = input_vec.get(1) else {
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
            self.process_history_list_all(my_shell, opt_writer, opt_stdout);
        } else if 1 == cmd_type {
            self.process_history_list_n(my_shell, opt_writer, opt_stdout, n_cmds);
        } else if 2 == cmd_type {
            self.process_history_load(input_vec, my_shell);
        } else if 3 == cmd_type {
            self.process_history_write(input_vec, my_shell);
        } else if 4 == cmd_type {
            self.process_history_append(input_vec, my_shell);
        }
    }

    fn process_pwd(&self, opt_writer: Option<PipeWriter>, opt_stdout: Option<File>) {
        let path = match env::current_dir() {
            Ok(path) => path,
            Err(e) => {
                eprintln!("pwd: Failed to get current dir: {e}");
                return;
            },
        };

        let msg = format!("{}\n", path.display());

        self.print_msg(msg, opt_writer, opt_stdout);
    }

    fn process_cd(&self, opt_writer: Option<PipeWriter>,
        opt_stdout: Option<File>) {
        let input_vec = self.get_args();
        let Some(new_dir) = input_vec.get(1) else {
            /* No arguments were passed to type. */
            return;
        };

        let mut new_dir = new_dir.clone();
        if new_dir == "~" {
            let Some(home) = env::home_dir() else {
                let msg = String::from("cd: ~: Failed to get home directory\n");
                self.print_msg(msg, opt_writer, opt_stdout);
                return;
            };
            new_dir = home.to_string_lossy().into_owned();
        }

        let res = env::set_current_dir(&new_dir);

        if let Err(e) = res {
            let msg = match e.kind() {
                std::io::ErrorKind::NotFound => format!("cd: {}: No such file or directory\n", new_dir),
                _ =>  format!("cd: {}: {}\n", new_dir, e),
            };
            self.print_msg(msg, opt_writer, opt_stdout);
        }
    }
}

fn process_history_write_02(history_file: &String, skip_cmds: usize, 
                                append: bool,
                                my_shell: &mut MyShell) {
    let history = my_shell.editor.history();
    
    let mut open_options = OpenOptions::new();
    match append {
        false => open_options.write(true).create(true),
        true => open_options.append(true),
    };

    let Ok(mut f) = open_options.open(history_file) else {
        eprintln!("{history_file}: Failed to open history file!");
        return;
    };

    let mut n_written = 0;
    let res = history
                .iter()
                .skip(skip_cmds)
                .map(|cmd| format!("{cmd}\n"))
                .try_for_each(|entry| {
                    let res = f.write_all(entry.as_bytes());
                    if res.is_ok() {
                        n_written += 1;
                    }
                    res
                });
    if let Err(e) = res {
        eprintln!("Failed to append all entries to history file: {e}");
    }
    my_shell.n_cmds_written += n_written;


    if let Err(e) = f.flush() {
        eprintln!("{history_file}: Failed to flush contents to history file: {e}");
    };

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

    fn get_shell_cmds(self) -> Vec<ShellCommand> {
        self.shell_cmds
    }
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
                eprintln!("Failed to get $PATH: {e}");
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

    fn common_prefix(matches: &[&String]) -> String {
        let Some(shortest_match) = matches.first() else {
            return String::new();
        };
        //println!("shortest_match: {}", shortest_match);

        (0..=shortest_match.len())
            .rev()
            .map(|i| shortest_match.get(0..i).unwrap())
            .map(|common| {
                    let found = matches.iter().all(|s| s.starts_with(common));
                    (common, found)
            })
            .find(|(_common, found)| *found)
            .unwrap_or( ("", false) )
            .0
            .to_string()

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

fn process_shell_cmds(mut shell_cmds: Vec<ShellCommand>, my_shell: &mut MyShell) {
    let mut children = Vec::<Option<Child>>::with_capacity(shell_cmds.len());
    let mut opt_child;
    let (mut left_pipe_reader, mut left_pipe_writer);
    let mut right_pipe_writer = Option::<PipeWriter>::None; 

    while let Some(shell_cmd) = shell_cmds.pop() {
        (left_pipe_reader, left_pipe_writer) = match shell_cmds.is_empty() {
            true => { (None, None)},
            false => {
                let (pipe_reader, pipe_writer) = match pipe() {
                    Ok((reader, writer)) => (reader, writer),
                    Err(e) => {
                        eprintln!("Failed to create a pipe: {e}");
                        break;
                    }
                };
                (Some(pipe_reader), Some(pipe_writer))
            },
        };

        opt_child = shell_cmd.process_cmdline
                                    (left_pipe_reader, 
                                     right_pipe_writer,
                                     my_shell);
        children.push(opt_child);
        right_pipe_writer = left_pipe_writer;
    }

    while let Some(opt_child) = children.pop() {
        if let Some(mut child) = opt_child {
            if let Err(e) =  child.wait() { 
               eprintln!("{e}"); 
            }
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
            process_history_write_02(&hfile, 0, false, self);
        }
    }
}

fn main() -> ExitCode {

    let config = Config::builder()
        .history_ignore_dups(false)
        .unwrap()
        .build();

    let Ok(mut editor) = DefaultEditor::with_config(config) else {
        eprintln!("Failed to create a rustyline editor.");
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
                    eprintln!("Failed to load history from {history_file_name}: {e}");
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
        if let Err(e)  = my_shell.editor.add_history_entry(trimmed) {
            eprintln!("Failed to add history entry to editor: {e}");
        }

        let mut sm = StateMachine::new();
        sm.process_input(trimmed);
        let shell_cmds = sm.get_shell_cmds();

        process_shell_cmds(shell_cmds, &mut my_shell);

        input.clear();
    }

    my_shell.on_exit();

    ExitCode::from(1)
}
