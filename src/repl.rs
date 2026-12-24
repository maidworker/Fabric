// custom compiler - trademarked by wudk

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

use crate::ast::dump_module;
use crate::bytecode::{listing, signature};
use crate::codes;
use crate::diag::{render_all, Diagnostics};
use crate::driver::{self, compile, Source};
use crate::fpm;
use crate::sema::Analysis;
use crate::span::SourceMap;
use crate::value::show;
use crate::vm::Machine;

pub enum Reply {
    Continue,
    Text(String),
    Error(String),
    Clear,
    Exit,
}

pub struct Session {
    map: SourceMap,
    machine: Machine,
    analysis: Analysis,
    history: Vec<String>,
    buffer: String,
    cwd: PathBuf,
    color: bool,
}

pub const CONSOLE_HELP: &str = "FABRIC INTERACTIVE CONSOLE

Enter Fabric statements directly.
Variables and functions persist between commands.
Blocks open with ':: {' and close with '}' and can span multiple lines.

CONSOLE COMMANDS:
    :help             Show this message
    :clear            Clear the terminal
    :exit, :quit      Exit Fabric
    :vars             List variables with their types and values
    :funcs            List defined functions with signatures
    :type <expr>      Show the static type of an expression
    :ast <code>       Show the syntax tree of a statement
    :bytecode <code>  Show the bytecode a statement compiles to
    :explain <code>   Explain a diagnostic code, e.g. :explain E0301
    :history          Show the statements run in this session
    :save <file>      Save this session's statements to a file
    :load <file>      Run a Fabric file inside this session
    :tasks            Show the number of scheduled tasks
    :reset            Forget all variables and functions
    :pwd              Show the working directory

PACKAGE COMMANDS:
    :package [--out DIR]   Build a .fpkg archive of the current project
    :pkg <command>         Run any fpm command: list, info, tree, verify, install ...
";

impl Session {
    pub fn new(cwd: PathBuf, out: Box<dyn Write>, color: bool) -> Self {
        Self {
            map: SourceMap::new(),
            machine: Machine::new(cwd.clone(), out),
            analysis: Analysis::default(),
            history: Vec::new(),
            buffer: String::new(),
            cwd,
            color,
        }
    }

    pub fn is_pending(&self) -> bool {
        !self.buffer.is_empty()
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    pub fn feed(&mut self, line: &str) -> Reply {
        let trimmed = line.trim();
        if self.buffer.is_empty() {
            if trimmed.is_empty() {
                return Reply::Continue;
            }
            if trimmed.starts_with(':') {
                return self.command(trimmed);
            }
        }
        self.buffer.push_str(line);
        self.buffer.push('\n');
        let text = self.buffer.clone();
        let name = format!("<console:{}>", self.history.len() + 1);
        self.execute(name, text, true)
    }

    fn execute(&mut self, name: String, text: String, interactive: bool) -> Reply {
        let mark = self.map.len();
        let build = compile(
            &mut self.map,
            vec![Source::new(name, text.clone())],
            Some(&self.analysis),
            &self.machine.functions,
        );
        if interactive && build.diags.is_incomplete_input() {
            self.map.truncate(mark);
            return Reply::Continue;
        }
        self.buffer.clear();
        let rendered = render_all(&self.map, &build.diags, self.color);
        let (Some(program), Some(analysis)) = (build.program, build.analysis) else {
            self.map.truncate(mark);
            return Reply::Error(rendered);
        };
        self.analysis = analysis;
        let result = self.machine.run_main(&program);
        self.machine.flush();
        self.history.push(text);
        match result {
            Ok(()) if rendered.is_empty() => Reply::Text(String::new()),
            Ok(()) => Reply::Error(rendered),
            Err(error) => {
                let runtime = render_all(&self.map, &error.diagnostics(&self.map), self.color);
                Reply::Error(format!("{rendered}{runtime}"))
            }
        }
    }

    fn dry_compile(&mut self, code: &str) -> Result<(crate::bytecode::Program, Analysis, String), String> {
        let mark = self.map.len();
        let build = compile(
            &mut self.map,
            vec![Source::new("<console:dry>", format!("{code}\n"))],
            Some(&self.analysis),
            &self.machine.functions,
        );
        let rendered = render_all(&self.map, &build.diags, self.color);
        let result = match (build.program, build.analysis) {
            (Some(program), Some(analysis)) => Ok((program, analysis, rendered)),
            _ => Err(rendered),
        };
        if result.is_err() {
            self.map.truncate(mark);
        }
        result
    }

    fn command(&mut self, line: &str) -> Reply {
        let (name, rest) = match line.split_once(char::is_whitespace) {
            Some((name, rest)) => (name, rest.trim()),
            None => (line, ""),
        };
        match name {
            ":help" => Reply::Text(format!("{CONSOLE_HELP}\n")),
            ":clear" => Reply::Clear,
            ":exit" | ":quit" => Reply::Exit,
            ":pwd" => Reply::Text(format!("{}\n", self.cwd.display())),
            ":tasks" => Reply::Text(format!("{} scheduled task(s)\n", self.machine.pending_tasks())),
            ":history" => Reply::Text(
                self.history
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| format!("{:>3}  {}\n", index + 1, entry.trim_end().replace('\n', "\n     ")))
                    .collect(),
            ),
            ":reset" => {
                self.machine.reset();
                self.analysis = Analysis::default();
                self.history.clear();
                self.map = SourceMap::new();
                Reply::Text("Session reset.\n".to_string())
            }
            ":vars" => {
                let vars = self.machine.vars();
                if vars.is_empty() {
                    return Reply::Text("No variables defined.\n".to_string());
                }
                let mut out = String::new();
                for (name, value, declared, borrowed) in vars {
                    let annotation = declared.map(|ty| format!(" $[{ty}]")).unwrap_or_default();
                    let flag = if borrowed { "  (borrowed)" } else { "" };
                    out.push_str(&format!(
                        "${name}{annotation}: {} = {}{flag}\n",
                        value.ty(),
                        show(&value)
                    ));
                }
                Reply::Text(out)
            }
            ":funcs" => {
                let mut signatures: Vec<String> = self
                    .machine
                    .functions
                    .values()
                    .map(|function| signature(function))
                    .collect();
                signatures.sort();
                if signatures.is_empty() {
                    return Reply::Text("No functions defined.\n".to_string());
                }
                Reply::Text(signatures.iter().map(|s| format!("def {s}\n")).collect())
            }
            ":type" => {
                if rest.is_empty() {
                    return Reply::Error("usage: :type <expression>\n".to_string());
                }
                let mark = self.map.len();
                let reply = match self.dry_compile(&format!("$__type == {rest}")) {
                    Ok((_, analysis, _)) => match analysis.exit_globals.get("__type") {
                        Some((ty, _)) => Reply::Text(format!("{ty}\n")),
                        None => Reply::Error("cannot determine a type\n".to_string()),
                    },
                    Err(rendered) => Reply::Error(rendered),
                };
                self.map.truncate(mark);
                reply
            }
            ":bytecode" => {
                if rest.is_empty() {
                    return Reply::Error("usage: :bytecode <code>\n".to_string());
                }
                let mark = self.map.len();
                let reply = match self.dry_compile(rest) {
                    Ok((program, _, _)) => Reply::Text(listing(Some(&self.map), &program)),
                    Err(rendered) => Reply::Error(rendered),
                };
                self.map.truncate(mark);
                reply
            }
            ":ast" => {
                if rest.is_empty() {
                    return Reply::Error("usage: :ast <code>\n".to_string());
                }
                let mut map = SourceMap::new();
                let mut diags = Diagnostics::new();
                let modules = driver::parse_sources(&mut map, vec![Source::new("<console>", format!("{rest}\n"))], &mut diags);
                if diags.has_errors() {
                    return Reply::Error(render_all(&map, &diags, self.color));
                }
                Reply::Text(modules.iter().map(|m| dump_module(&map, m)).collect())
            }
            ":explain" => match codes::explain(rest) {
                Some(text) => Reply::Text(text),
                None => Reply::Error(format!("unknown diagnostic code `{rest}`\n")),
            },
            ":save" => {
                if rest.is_empty() {
                    return Reply::Error("usage: :save <file>\n".to_string());
                }
                let path = self.cwd.join(rest);
                match fs::write(&path, self.history.concat()) {
                    Ok(()) => Reply::Text(format!("Saved {} statement(s) to {}\n", self.history.len(), path.display())),
                    Err(error) => Reply::Error(format!("cannot write {}: {error}\n", path.display())),
                }
            }
            ":load" => {
                if rest.is_empty() {
                    return Reply::Error("usage: :load <file>\n".to_string());
                }
                let path = self.cwd.join(rest);
                match fs::read_to_string(&path) {
                    Ok(text) => self.execute(path.display().to_string(), text.trim_start_matches('\u{feff}').to_string(), false),
                    Err(error) => Reply::Error(format!("cannot read {}: {error}\n", path.display())),
                }
            }
            ":package" | ":pkg" => {
                let mut args: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
                if name == ":package" {
                    args.insert(0, "package".to_string());
                }
                if args.is_empty() || matches!(args[0].as_str(), "check" | "build" | "run" | "test") {
                    return Reply::Error("usage: :pkg <fpm command>, for example :pkg list\n".to_string());
                }
                match fpm::execute(&args, &self.cwd) {
                    Ok(text) => Reply::Text(text),
                    Err(fail) => Reply::Error(format!("{}\n", fail.message)),
                }
            }
            other => Reply::Error(format!("unknown console command `{other}`; type :help\n")),
        }
    }
}

pub fn interactive() -> i32 {
    println!("Fabric {}", env!("CARGO_PKG_VERSION"));
    println!("Interactive console");
    println!("Type :help for commands.");
    println!();

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let color = io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let mut session = Session::new(cwd, Box::new(io::stdout()), color);
    let stdin = io::stdin();

    loop {
        print!("{}", if session.is_pending() { "... " } else { ">>> " });
        if io::stdout().flush().is_err() {
            break;
        }
        let mut input = String::new();
        match stdin.lock().read_line(&mut input) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {}
            Err(error) => {
                eprintln!("input error: {error}");
                break;
            }
        }
        let input = input.trim_end_matches('\n').trim_end_matches('\r');
        match session.feed(input) {
            Reply::Continue => {}
            Reply::Text(text) => print!("{text}"),
            Reply::Error(text) => eprint!("{text}"),
            Reply::Clear => {
                print!("\x1b[2J\x1b[H");
                let _ = io::stdout().flush();
            }
            Reply::Exit => break,
        }
    }
    println!("Leaving Fabric.");
    0
}
