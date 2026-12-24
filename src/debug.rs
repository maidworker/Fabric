use std::io::{BufRead, Write};

use crate::span::{SourceMap, Span};
use crate::vm::{DebugView, Debugger};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Step,
    Next(usize),
    Finish(usize),
    Run,
}

pub struct Session {
    map: SourceMap,
    input: Box<dyn BufRead>,
    output: Box<dyn Write>,
    breaks: Vec<(Option<String>, usize)>,
    mode: Mode,
    last: Option<(u32, usize, usize)>,
    previous: String,
    ended_input: bool,
}

impl Session {
    pub fn new(map: SourceMap, input: Box<dyn BufRead>, output: Box<dyn Write>) -> Self {
        Self { map, input, output, breaks: Vec::new(), mode: Mode::Step, last: None, previous: String::new(), ended_input: false }
    }

    pub fn add_break(&mut self, spec: &str) -> Result<(), String> {
        let (file, line) = match spec.rsplit_once(':') {
            Some((file, line)) => (Some(file.to_string()), line),
            None => (None, spec),
        };
        let line: usize = line.trim().parse().map_err(|_| format!("`{spec}` is not a line number or FILE:LINE"))?;
        if line == 0 {
            return Err("lines start at 1".into());
        }
        if !self.breaks.contains(&(file.clone(), line)) {
            self.breaks.push((file, line));
        }
        Ok(())
    }

    fn line_of(&self, span: Span) -> usize {
        self.map.locate(span).line
    }

    fn describe(&self, span: Span) -> String {
        self.map.describe(span)
    }

    fn source_line(&self, span: Span, line: usize) -> String {
        self.map
            .get(span.file)
            .and_then(|file| file.text.lines().nth(line.saturating_sub(1)))
            .map(|text| text.trim_end().to_string())
            .unwrap_or_default()
    }

    fn hits_break(&self, span: Span, line: usize) -> bool {
        let name = self.map.name(span.file);
        self.breaks.iter().any(|(file, wanted)| {
            *wanted == line && file.as_ref().is_none_or(|file| name == file || name.ends_with(&format!("/{file}")) || name.ends_with(&format!("\\{file}")))
        })
    }

    fn say(&mut self, text: &str) {
        let _ = writeln!(self.output, "{text}");
        let _ = self.output.flush();
    }

    fn show_stop(&mut self, view: &DebugView<'_>, line: usize) {
        let place = self.describe(view.span);
        let text = self.source_line(view.span, line);
        self.say(&format!("{place}  in {}", view.function));
        self.say(&format!("{line:>5} | {text}"));
    }

    fn list(&mut self, span: Span, line: usize) {
        let Some(file) = self.map.get(span.file) else { return };
        let from = line.saturating_sub(5).max(1);
        let rows: Vec<String> = file
            .text
            .lines()
            .enumerate()
            .skip(from - 1)
            .take(11)
            .map(|(index, text)| format!("{}{:>4} | {}", if index + 1 == line { "->" } else { "  " }, index + 1, text.trim_end()))
            .collect();
        for row in rows {
            self.say(&row);
        }
    }

    fn prompt(&mut self, view: &DebugView<'_>, line: usize) -> bool {
        loop {
            let _ = write!(self.output, "(fabric-debug) ");
            let _ = self.output.flush();
            let mut text = String::new();
            let read = self.input.read_line(&mut text).unwrap_or(0);
            if read == 0 {
                if !self.ended_input {
                    self.say("");
                    self.say("end of input: continuing");
                    self.ended_input = true;
                }
                self.mode = Mode::Run;
                self.breaks.clear();
                return true;
            }
            let mut command = text.trim().to_string();
            if command.is_empty() {
                command = self.previous.clone();
            } else {
                self.previous = command.clone();
            }
            let (word, rest) = match command.split_once(char::is_whitespace) {
                Some((word, rest)) => (word.to_string(), rest.trim().to_string()),
                None => (command.clone(), String::new()),
            };
            match word.as_str() {
                "s" | "step" => {
                    self.mode = Mode::Step;
                    return true;
                }
                "n" | "next" => {
                    self.mode = Mode::Next(view.depth);
                    return true;
                }
                "f" | "finish" => {
                    self.mode = Mode::Finish(view.depth);
                    return true;
                }
                "c" | "continue" | "r" | "run" => {
                    self.mode = Mode::Run;
                    return true;
                }
                "q" | "quit" | "exit" => return false,
                "b" | "break" => {
                    let spec = if rest.is_empty() { line.to_string() } else { rest };
                    match self.add_break(&spec) {
                        Ok(()) => self.say(&format!("breakpoint set at {spec}")),
                        Err(message) => self.say(&message),
                    }
                }
                "d" | "delete" => {
                    if rest.is_empty() {
                        self.breaks.clear();
                        self.say("all breakpoints deleted");
                    } else {
                        let before = self.breaks.len();
                        let wanted = rest.rsplit_once(':').map_or(rest.as_str(), |(_, line)| line).trim().to_string();
                        self.breaks.retain(|(_, at)| at.to_string() != wanted);
                        self.say(if self.breaks.len() < before { "breakpoint deleted" } else { "no such breakpoint" });
                    }
                }
                "breaks" | "breakpoints" => {
                    if self.breaks.is_empty() {
                        self.say("no breakpoints");
                    }
                    let rows: Vec<String> = self.breaks.iter().map(|(file, at)| format!("{}{at}", file.as_ref().map(|file| format!("{file}:")).unwrap_or_default())).collect();
                    for row in rows {
                        self.say(&row);
                    }
                }
                "l" | "list" => self.list(view.span, line),
                "bt" | "where" | "backtrace" => {
                    let rows: Vec<String> = view.trace().iter().enumerate().map(|(index, (name, span))| format!("#{index} {name}  at {}", self.describe(*span))).collect();
                    for row in rows {
                        self.say(&row);
                    }
                }
                "locals" => {
                    let rows = view.locals();
                    if rows.is_empty() {
                        self.say("no local variables here");
                    }
                    for (name, value) in rows {
                        self.say(&format!("${name} = {value}"));
                    }
                }
                "globals" => {
                    let rows = view.globals();
                    if rows.is_empty() {
                        self.say("no global variables yet");
                    }
                    for (name, value) in rows {
                        self.say(&format!("${name} = {value}"));
                    }
                }
                "p" | "print" => {
                    let name = rest.trim_start_matches('$');
                    match view.lookup(name) {
                        Some(value) => self.say(&format!("${name} = {value}")),
                        None => self.say(&format!("${name} does not exist here")),
                    }
                }
                "h" | "help" | "?" => {
                    for row in [
                        "step, s            run to the next line, entering calls",
                        "next, n            run to the next line in this function",
                        "finish, f          run until this function returns",
                        "continue, c        run to the next breakpoint",
                        "break [FILE:]LINE  set a breakpoint (no argument: the current line)",
                        "delete [LINE]      remove one breakpoint, or all",
                        "breaks             list breakpoints",
                        "list, l            show source around the current line",
                        "bt                 show the call stack",
                        "locals, globals    show variables",
                        "print $name, p     show one variable",
                        "quit, q            stop the program",
                        "an empty line repeats the previous command",
                    ] {
                        self.say(row);
                    }
                }
                other => self.say(&format!("unknown command `{other}`; type help")),
            }
        }
    }
}

impl Debugger for Session {
    fn at(&mut self, view: &DebugView<'_>) -> bool {
        if view.span == Span::default() {
            return true;
        }
        let line = self.line_of(view.span);
        let key = (view.span.file, line, view.depth);
        let changed = self.last != Some(key);
        self.last = Some(key);
        if !changed {
            return true;
        }
        let stop = match self.mode {
            Mode::Step => true,
            Mode::Next(depth) => view.depth <= depth,
            Mode::Finish(depth) => view.depth < depth,
            Mode::Run => self.hits_break(view.span, line),
        };
        if !stop {
            return true;
        }
        self.show_stop(view, line);
        self.prompt(view, line)
    }
}
