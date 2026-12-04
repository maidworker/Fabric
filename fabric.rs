// custom compiler - trademarked by wudk

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const BUILTINS: [(&str, &str); 4] = [("print", ""), ("wait", "bind"), ("run", "crate"), ("clean", "maid")];
const KEYWORDS: [&str; 11] = ["def", "end", "if", "else", "while", "return", "and", "or", "not", "true", "false"];
const SYMBOLS: [&str; 16] = ["::", "==", "!~", "<=", ">=", "~", ":", "<", ">", "+", "-", "*", "/", "(", ")", ","];
const LEVELS: [&[&str]; 5] = [&["or"], &["and"], &["~", "!~", "<", ">", "<=", ">="], &["+", "-"], &["*", "/"]];

type Error = (usize, String);

#[derive(Clone, Copy, PartialEq)]
enum Kind { Comment, Str, Type, Var, Lib, Borrow, Number, Name, Symbol, Space, Bad }

#[derive(Clone, Debug, PartialEq)]
enum Value { Num(f64), Text(Rc<str>), Bool(bool), Nil }

#[derive(Clone, Debug)]
enum Op {
    Push(Value),
    Load(String),
    State(String),
    Set(String, Option<String>),
    Borrow(String, bool),
    Clean(String),
    Binary(String),
    Not,
    AssertBool,
    Jump(usize),
    JumpFalse(usize),
    SkipFalse(usize),
    Call(String, usize),
    Start(String, usize),
    Wait,
    Run(bool),
    Pop,
    Return,
}

enum Expr {
    Value(Value),
    Var(String),
    State(String),
    Not(Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

type Code = Vec<(Op, usize)>;

struct Function { params: Vec<String>, code: Rc<Code>, waits: bool }

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

fn span(text: &str, test: fn(char) -> bool) -> usize {
    text.find(|c| !test(c)).unwrap_or(text.len())
}

fn borrow_length(text: &str) -> Option<usize> {
    for (head, digit) in [(">t,", '1'), ("<t,", '0')] {
        if let Some(rest) = text.strip_prefix(head) {
            if let Some(tail) = rest.trim_start().strip_prefix(digit) {
                if !tail.starts_with(word) {
                    return Some(text.len() - tail.len());
                }
            }
        }
    }
    None
}

fn token(text: &str) -> (Kind, usize) {
    let first = text.chars().next().unwrap();
    let name_start = |t: &str| t.starts_with(|c: char| c.is_alphabetic() || c == '_');
    if first == '^' {
        return (Kind::Comment, text.find('\n').unwrap_or(text.len()));
    }
    if first == '"' {
        if let Some(end) = text[1..].find('"') {
            return (Kind::Str, end + 2);
        }
    }
    for t in ["$[string]", "$[number]", "$[bool]"] {
        if text.starts_with(t) {
            return (Kind::Type, t.len());
        }
    }
    if first == '$' && name_start(&text[1..]) {
        let mut length = 1 + span(&text[1..], word);
        if let Some(rest) = text[length..].strip_prefix(".State") {
            if !rest.starts_with(word) {
                length += 6;
            }
        }
        return (Kind::Var, length);
    }
    for lib in ["%lint", "%bind", "%crate", "%maid"] {
        if text.starts_with(lib) && !text[lib.len()..].starts_with(word) {
            return (Kind::Lib, lib.len());
        }
    }
    if let Some(length) = borrow_length(text) {
        return (Kind::Borrow, length);
    }
    if first.is_ascii_digit() {
        let mut length = span(text, |c| c.is_ascii_digit());
        if let Some(rest) = text[length..].strip_prefix('.') {
            let decimals = span(rest, |c| c.is_ascii_digit());
            if decimals > 0 {
                length += decimals + 1;
            }
        }
        return (Kind::Number, length);
    }
    if name_start(text) {
        return (Kind::Name, span(text, word));
    }
    if let Some(symbol) = SYMBOLS.iter().find(|s| text.starts_with(**s)) {
        return (Kind::Symbol, symbol.len());
    }
    if first.is_whitespace() {
        return (Kind::Space, span(text, char::is_whitespace));
    }
    (Kind::Bad, first.len_utf8())
}

fn lex(mut text: &str) -> Vec<(Kind, &str)> {
    let mut tokens = Vec::new();
    while !text.is_empty() {
        let (kind, length) = token(text);
        tokens.push((kind, &text[..length]));
        text = &text[length..];
    }
    tokens
}

struct Line { number: usize, tokens: Vec<(Kind, String)>, position: usize }

impl Line {
    fn fail<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        Err((self.number, message.into()))
    }

    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.position).map(|t| t.1.as_str())
    }

    fn kind(&self) -> Option<Kind> {
        self.tokens.get(self.position).map(|t| t.0)
    }

    fn take(&mut self) -> Result<String, Error> {
        match self.tokens.get(self.position) {
            Some(t) => {
                self.position += 1;
                Ok(t.1.clone())
            }
            None => self.fail("expected more, got end of line"),
        }
    }

    fn accept(&mut self, expected: &str) -> bool {
        let found = self.peek() == Some(expected);
        if found {
            self.position += 1;
        }
        found
    }

    fn expect(&mut self, expected: &str) -> Result<(), Error> {
        if self.accept(expected) {
            return Ok(());
        }
        self.fail(format!("expected {expected}, got {}", self.peek().unwrap_or("end of line")))
    }

    fn finish(&self) -> Result<(), Error> {
        match self.peek() {
            Some(t) => self.fail(format!("unexpected {t}")),
            None => Ok(()),
        }
    }

    fn expression(&mut self, level: usize) -> Result<Expr, Error> {
        if level == 2 && self.accept("not") {
            return Ok(Expr::Not(Box::new(self.expression(2)?)));
        }
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut node = self.expression(level + 1)?;
        while self.peek().map_or(false, |t| LEVELS[level].contains(&t)) {
            let symbol = self.take()?;
            node = Expr::Binary(symbol, Box::new(node), Box::new(self.expression(level + 1)?));
        }
        Ok(node)
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        if self.accept("-") {
            let zero = Box::new(Expr::Value(Value::Num(0.0)));
            return Ok(Expr::Binary("-".into(), zero, Box::new(self.unary()?)));
        }
        let kind = self.kind();
        let text = self.take()?;
        Ok(match (kind, text.as_str()) {
            (Some(Kind::Number), _) => Expr::Value(Value::Num(text.parse().unwrap())),
            (Some(Kind::Str), _) => Expr::Value(Value::Text(text[1..text.len() - 1].into())),
            (_, "true") => Expr::Value(Value::Bool(true)),
            (_, "false") => Expr::Value(Value::Bool(false)),
            (Some(Kind::Var), _) => match text[1..].strip_suffix(".State") {
                Some(name) => Expr::State(name.into()),
                None => Expr::Var(text[1..].into()),
            },
            (_, "(") => {
                let node = self.expression(0)?;
                self.expect(")")?;
                node
            }
            (Some(Kind::Name), name) if !KEYWORDS.contains(&name) => {
                self.expect("(")?;
                let mut args = Vec::new();
                while !self.accept(")") {
                    args.push(self.expression(0)?);
                    if self.peek() != Some(")") {
                        self.expect(",")?;
                    }
                }
                Expr::Call(text.clone(), args)
            }
            _ => return self.fail(format!("unexpected {text}")),
        })
    }
}

struct Compiler {
    lines: std::vec::IntoIter<Line>,
    functions: HashMap<String, Function>,
    code: Code,
    waits: bool,
}

impl Compiler {
    fn emit(&mut self, op: Op, line: usize) -> usize {
        self.code.push((op, line));
        self.code.len() - 1
    }

    fn patch(&mut self, at: usize) {
        let here = self.code.len();
        if let Op::Jump(target) | Op::JumpFalse(target) | Op::SkipFalse(target) = &mut self.code[at].0 {
            *target = here;
        }
    }

    fn value(&mut self, expr: Expr, line: usize) {
        match expr {
            Expr::Value(v) => { self.emit(Op::Push(v), line); }
            Expr::Var(name) => { self.emit(Op::Load(name), line); }
            Expr::State(name) => { self.emit(Op::State(name), line); }
            Expr::Not(inner) => {
                self.value(*inner, line);
                self.emit(Op::Not, line);
            }
            Expr::Binary(symbol, left, right) if symbol == "and" || symbol == "or" => {
                self.value(*left, line);
                let otherwise = self.emit(Op::JumpFalse(0), line);
                if symbol == "and" {
                    self.value(*right, line);
                    self.emit(Op::AssertBool, line);
                    let end = self.emit(Op::Jump(0), line);
                    self.patch(otherwise);
                    self.emit(Op::Push(Value::Bool(false)), line);
                    self.patch(end);
                } else {
                    self.emit(Op::Push(Value::Bool(true)), line);
                    let end = self.emit(Op::Jump(0), line);
                    self.patch(otherwise);
                    self.value(*right, line);
                    self.emit(Op::AssertBool, line);
                    self.patch(end);
                }
            }
            Expr::Binary(symbol, left, right) => {
                self.value(*left, line);
                self.value(*right, line);
                self.emit(Op::Binary(symbol), line);
            }
            Expr::Call(name, args) => {
                let count = args.len();
                for arg in args {
                    self.value(arg, line);
                }
                self.emit(Op::Call(name, count), line);
            }
        }
    }

    fn block(&mut self, inside: bool, top: bool) -> Result<Option<Line>, Error> {
        while let Some(mut line) = self.lines.next() {
            let first = line.peek().unwrap().to_string();
            match first.as_str() {
                "end" | "else" => return Ok(Some(line)),
                "def" if !top => return line.fail("def is only allowed at the top level"),
                "def" => self.define(line)?,
                "if" | "while" => {
                    line.position += 1;
                    let start = self.code.len();
                    let condition = line.expression(0)?;
                    line.expect(":")?;
                    line.finish()?;
                    self.value(condition, line.number);
                    let skip = self.emit(Op::JumpFalse(0), line.number);
                    let mut closer = self.block(inside, false)?;
                    if first == "while" {
                        self.emit(Op::Jump(start), line.number);
                        self.patch(skip);
                    } else if closer.as_ref().map_or(false, |c| c.peek() == Some("else")) {
                        let mut other = closer.unwrap();
                        other.position += 1;
                        other.expect(":")?;
                        other.finish()?;
                        let end = self.emit(Op::Jump(0), line.number);
                        self.patch(skip);
                        closer = self.block(inside, false)?;
                        self.patch(end);
                    } else {
                        self.patch(skip);
                    }
                    close(line.number, closer)?;
                }
                _ => self.statement(line, inside)?,
            }
        }
        Ok(None)
    }

    fn define(&mut self, mut line: Line) -> Result<(), Error> {
        line.expect("def")?;
        let kind = line.kind();
        let name = line.take()?;
        let builtin = BUILTINS.iter().any(|b| b.0 == name);
        if kind != Some(Kind::Name) || builtin || KEYWORDS.contains(&name.as_str()) || self.functions.contains_key(&name) {
            return line.fail(format!("cannot define {name}"));
        }
        line.expect("(")?;
        let mut params = Vec::new();
        while !line.accept(")") {
            if line.kind() != Some(Kind::Var) {
                return line.fail("parameters must be $variables");
            }
            params.push(line.take()?[1..].to_string());
            if line.peek() != Some(")") {
                line.expect(",")?;
            }
        }
        line.expect(":")?;
        line.finish()?;
        let outer = std::mem::take(&mut self.code);
        self.waits = false;
        let closer = self.block(true, false)?;
        close(line.number, closer)?;
        self.emit(Op::Push(Value::Nil), line.number);
        self.emit(Op::Return, line.number);
        let code = Rc::new(std::mem::replace(&mut self.code, outer));
        self.functions.insert(name, Function { params, code, waits: self.waits });
        Ok(())
    }

    fn statement(&mut self, mut line: Line, inside: bool) -> Result<(), Error> {
        let mut lib = String::new();
        if line.kind() == Some(Kind::Lib) {
            lib = line.take()?[1..].to_string();
            line.expect(":")?;
        }
        let mut skips = Vec::new();
        loop {
            let check = self.part(&mut line, &lib, inside)?;
            let more = line.accept("::");
            match check {
                Some(true) if !more => return line.fail("a check needs ':: action' after it"),
                Some(true) => skips.push(self.emit(Op::JumpFalse(0), line.number)),
                Some(false) if more => skips.push(self.emit(Op::SkipFalse(0), line.number)),
                Some(false) => { self.emit(Op::Pop, line.number); }
                None => {}
            }
            if !more {
                break;
            }
        }
        line.finish()?;
        for skip in skips {
            self.patch(skip);
        }
        Ok(())
    }

    fn part(&mut self, line: &mut Line, lib: &str, inside: bool) -> Result<Option<bool>, Error> {
        let number = line.number;
        let need = |owner: &str, action: &str| {
            if lib == owner { Ok(()) } else { Err((number, format!("{action} belongs to %{owner}"))) }
        };
        if line.accept("return") {
            if !inside {
                return line.fail("return is only allowed inside def");
            }
            if matches!(line.peek(), None | Some("::")) {
                self.emit(Op::Push(Value::Nil), number);
            } else {
                let result = line.expression(0)?;
                self.value(result, number);
            }
            self.emit(Op::Return, number);
            return Ok(None);
        }
        if line.kind() == Some(Kind::Var) {
            let start = line.position;
            let name = line.take()?[1..].to_string();
            let declared = if line.kind() == Some(Kind::Type) {
                let text = line.take()?;
                Some(text[2..text.len() - 1].to_string())
            } else {
                None
            };
            if declared.is_some() || line.peek() == Some("==") {
                line.expect("==")?;
                if name.contains('.') || name == "now" {
                    return line.fail(format!("${name} is read-only"));
                }
                let source = line.expression(0)?;
                self.value(source, number);
                self.emit(Op::Set(name, declared), number);
                return Ok(None);
            }
            if line.kind() == Some(Kind::Borrow) {
                let flag = line.take()?.ends_with('1');
                if flag { need("lint", "borrow")? } else { need("crate", "release")? }
                if name.contains('.') {
                    return line.fail("borrow the variable, not its State");
                }
                self.emit(Op::Borrow(name, flag), number);
                return Ok(None);
            }
            line.position = start;
        }
        let node = line.expression(0)?;
        let Expr::Call(name, mut args) = node else {
            self.value(node, number);
            return Ok(Some(true));
        };
        if let Some((_, owner)) = BUILTINS.iter().find(|b| b.0 == name && !b.1.is_empty()) {
            need(owner, &name)?;
        }
        match name.as_str() {
            "wait" => {
                if !inside {
                    return line.fail("wait is only allowed inside def");
                }
                if args.len() != 1 {
                    return line.fail("wait takes one delay");
                }
                self.waits = true;
                self.value(args.remove(0), number);
                self.emit(Op::Wait, number);
            }
            "run" => {
                if inside {
                    return line.fail("run is only allowed outside def");
                }
                if args.len() > 1 {
                    return line.fail("run takes at most one time limit");
                }
                let limited = args.pop().map(|limit| self.value(limit, number)).is_some();
                self.emit(Op::Run(limited), number);
            }
            "clean" => match args.as_slice() {
                [Expr::Var(target)] => { self.emit(Op::Clean(target.clone()), number); }
                _ => return line.fail("clean takes one $variable"),
            },
            _ if lib == "lint" && name != "print" => {
                let count = args.len();
                for arg in args {
                    self.value(arg, number);
                }
                self.emit(Op::Start(name, count), number);
            }
            _ => {
                self.value(Expr::Call(name, args), number);
                return Ok(Some(false));
            }
        }
        Ok(None)
    }
}

fn close(opener: usize, closer: Option<Line>) -> Result<(), Error> {
    match closer {
        Some(mut line) if line.peek() == Some("end") => {
            line.position += 1;
            line.finish()
        }
        _ => Err((opener, "block is missing its end".into())),
    }
}

fn compile(source: &str) -> Result<(Code, HashMap<String, Function>), Error> {
    let mut lines = Vec::new();
    for (index, text) in source.lines().enumerate() {
        let mut tokens = Vec::new();
        for (kind, part) in lex(text) {
            match kind {
                Kind::Bad => return Err((index + 1, format!("unexpected character '{part}'"))),
                Kind::Space | Kind::Comment => {}
                _ => tokens.push((kind, part.to_string())),
            }
        }
        if !tokens.is_empty() {
            lines.push(Line { number: index + 1, tokens, position: 0 });
        }
    }
    let mut compiler = Compiler { lines: lines.into_iter(), functions: HashMap::new(), code: Vec::new(), waits: false };
    if let Some(closer) = compiler.block(false, true)? {
        return Err((closer.number, format!("{} without an open block", closer.tokens[0].1)));
    }
    Ok((compiler.code, compiler.functions))
}

fn show(value: &Value) -> String {
    match value {
        Value::Num(n) if *n == 0.0 => "0".into(),
        Value::Num(n) => n.to_string(),
        Value::Text(t) => t.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Nil => "nil".into(),
    }
}

fn truth(value: Value) -> Result<bool, String> {
    match value {
        Value::Bool(b) => Ok(b),
        other => Err(format!("expected a check, got {}", show(&other))),
    }
}

fn number(value: Value) -> Result<f64, String> {
    match value {
        Value::Num(n) => Ok(n),
        other => Err(format!("expected a number, got {}", show(&other))),
    }
}

fn binary(symbol: &str, a: Value, b: Value) -> Result<Value, String> {
    use Value::{Bool, Num, Text};
    Ok(match (symbol, a, b) {
        ("~", a, b) => Bool(a == b),
        ("!~", a, b) => Bool(a != b),
        ("+", Text(a), Text(b)) => Text(format!("{a}{b}").into()),
        ("/", Num(_), Num(b)) if b == 0.0 => return Err("division by zero".into()),
        ("+", Num(a), Num(b)) => Num(a + b),
        ("-", Num(a), Num(b)) => Num(a - b),
        ("*", Num(a), Num(b)) => Num(a * b),
        ("/", Num(a), Num(b)) => Num(a / b),
        ("<", Num(a), Num(b)) => Bool(a < b),
        (">", Num(a), Num(b)) => Bool(a > b),
        ("<=", Num(a), Num(b)) => Bool(a <= b),
        (">=", Num(a), Num(b)) => Bool(a >= b),
        (_, a, b) => return Err(format!("cannot use {symbol} on {} and {}", show(&a), show(&b))),
    })
}

struct Slot { value: Value, declared: Option<String>, borrowed: bool }

type Scope = HashMap<String, Slot>;

struct Frame { code: Rc<Code>, at: usize, locals: Option<Scope> }

struct Task { frames: Vec<Frame>, stack: Vec<Value> }

struct Machine {
    functions: HashMap<String, Function>,
    globals: Scope,
    queue: BTreeMap<(u64, u64), Task>,
    order: u64,
    now: f64,
}

fn scope<'a>(name: &str, locals: &'a mut Option<Scope>, globals: &'a mut Scope) -> Result<&'a mut Scope, String> {
    match locals {
        Some(local) if local.contains_key(name) => Ok(local),
        _ if globals.contains_key(name) => Ok(globals),
        _ => Err(format!("${name} does not exist")),
    }
}

impl Machine {
    fn schedule(&mut self, delay: f64, task: Task) {
        self.order += 1;
        self.queue.insert(((self.now + delay).to_bits(), self.order), task);
    }

    fn run(&mut self, limit: Option<f64>) -> Result<(), Error> {
        while let Some((&(time, _), _)) = self.queue.first_key_value() {
            if limit.map_or(false, |l| f64::from_bits(time) >= l) {
                break;
            }
            let (_, mut task) = self.queue.pop_first().unwrap();
            self.now = f64::from_bits(time);
            if let Some(delay) = self.resume(&mut task)? {
                self.schedule(delay, task);
            }
        }
        if let Some(l) = limit {
            self.now = self.now.max(l);
        }
        Ok(())
    }

    fn resume(&mut self, task: &mut Task) -> Result<Option<f64>, Error> {
        while let Some(frame) = task.frames.last_mut() {
            let Some((op, line)) = frame.code.get(frame.at).cloned() else {
                task.frames.pop();
                continue;
            };
            frame.at += 1;
            if let Op::Run(limited) = op {
                let limit = if limited {
                    Some(number(task.stack.pop().unwrap()).map_err(|m| (line, m))?)
                } else {
                    None
                };
                self.run(limit)?;
                continue;
            }
            if let Some(delay) = self.step(op, task).map_err(|m| (line, m))? {
                return Ok(Some(delay));
            }
        }
        Ok(None)
    }

    fn enter(&self, name: &str, count: usize, stack: &mut Vec<Value>) -> Result<(Frame, bool), String> {
        let function = self.functions.get(name).ok_or(format!("{name} is not defined"))?;
        if function.params.len() != count {
            return Err(format!("{name} takes {} argument(s), got {count}", function.params.len()));
        }
        let args = stack.split_off(stack.len() - count);
        let locals = function
            .params
            .iter()
            .cloned()
            .zip(args.into_iter().map(|value| Slot { value, declared: None, borrowed: false }))
            .collect();
        Ok((Frame { code: function.code.clone(), at: 0, locals: Some(locals) }, function.waits))
    }

    fn step(&mut self, op: Op, task: &mut Task) -> Result<Option<f64>, String> {
        let depth = task.frames.len();
        let frame = task.frames.last_mut().unwrap();
        let stack = &mut task.stack;
        match op {
            Op::Push(value) => stack.push(value),
            Op::Load(name) if name == "now" => stack.push(Value::Num(self.now)),
            Op::Load(name) => {
                let value = scope(&name, &mut frame.locals, &mut self.globals)?[&name].value.clone();
                stack.push(value);
            }
            Op::State(name) => {
                let borrowed = scope(&name, &mut frame.locals, &mut self.globals)?[&name].borrowed;
                stack.push(Value::Num(if borrowed { 1.0 } else { 0.0 }));
            }
            Op::Set(name, declared) => {
                let value = stack.pop().unwrap();
                let table = match &mut frame.locals {
                    Some(local) if declared.is_some() || local.contains_key(&name) || !self.globals.contains_key(&name) => local,
                    _ => &mut self.globals,
                };
                let old = table.get(&name);
                let borrowed = old.map_or(false, |slot| slot.borrowed);
                let declared = declared.or_else(|| old.and_then(|slot| slot.declared.clone()));
                if let Some(kind) = &declared {
                    let fits = matches!(
                        (kind.as_str(), &value),
                        ("string", Value::Text(_)) | ("number", Value::Num(_)) | ("bool", Value::Bool(_))
                    );
                    if !fits {
                        return Err(format!("${name} is $[{kind}], cannot hold {}", show(&value)));
                    }
                }
                table.insert(name, Slot { value, declared, borrowed });
            }
            Op::Borrow(name, flag) => {
                let table = scope(&name, &mut frame.locals, &mut self.globals)?;
                table.get_mut(&name).unwrap().borrowed = flag;
            }
            Op::Clean(name) => {
                let table = scope(&name, &mut frame.locals, &mut self.globals)?;
                if table[&name].borrowed {
                    return Err(format!("%maid cannot clean ${name} while it is borrowed"));
                }
                table.remove(&name);
            }
            Op::Binary(symbol) => {
                let b = stack.pop().unwrap();
                let a = stack.pop().unwrap();
                stack.push(binary(&symbol, a, b)?);
            }
            Op::Not => {
                let value = truth(stack.pop().unwrap())?;
                stack.push(Value::Bool(!value));
            }
            Op::AssertBool => {
                let value = truth(stack.pop().unwrap())?;
                stack.push(Value::Bool(value));
            }
            Op::Jump(target) => frame.at = target,
            Op::JumpFalse(target) => {
                if !truth(stack.pop().unwrap())? {
                    frame.at = target;
                }
            }
            Op::SkipFalse(target) => {
                if stack.pop() == Some(Value::Bool(false)) {
                    frame.at = target;
                }
            }
            Op::Call(name, count) if name == "print" => {
                let parts: Vec<String> = stack.split_off(stack.len() - count).iter().map(show).collect();
                println!("{}", parts.join(" "));
                stack.push(Value::Nil);
            }
            Op::Call(name, count) => {
                if BUILTINS.iter().any(|b| b.0 == name) {
                    return Err(format!("{name} cannot be used inside an expression"));
                }
                let (next, waits) = self.enter(&name, count, stack)?;
                if waits {
                    return Err(format!("{name} uses wait, so start it with %lint : {name}(...)"));
                }
                if depth >= 1000 {
                    return Err("too much recursion".into());
                }
                task.frames.push(next);
            }
            Op::Start(name, count) => {
                let (next, _) = self.enter(&name, count, stack)?;
                self.schedule(0.0, Task { frames: vec![next], stack: Vec::new() });
            }
            Op::Wait => {
                let delay = number(stack.pop().unwrap())?;
                if delay < 0.0 {
                    return Err("wait cannot be negative".into());
                }
                return Ok(Some(delay));
            }
            Op::Pop => {
                stack.pop();
            }
            Op::Return => {
                task.frames.pop();
            }
            Op::Run(_) => unreachable!(),
        }
        Ok(None)
    }
}

fn color(source: &str) -> String {
    lex(source)
        .into_iter()
        .map(|(kind, text)| {
            let code = match kind {
                Kind::Comment => 90,
                Kind::Str => 32,
                Kind::Type => 36,
                Kind::Var => 94,
                Kind::Lib => 95,
                Kind::Borrow => 91,
                Kind::Number => 33,
                Kind::Name if KEYWORDS.contains(&text) => 35,
                Kind::Name if BUILTINS.iter().any(|b| b.0 == text) => 96,
                Kind::Name => 93,
                Kind::Symbol => 37,
                Kind::Space | Kind::Bad => return text.to_string(),
            };
            format!("\x1b[{code}m{text}\x1b[0m")
        })
        .collect()
}

fn listing(name: &str, code: &Code) {
    println!("== {name}");
    for (index, (op, line)) in code.iter().enumerate() {
        println!("{index:4}  line {line:<4} {op:?}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flags: Vec<&String> = args.iter().filter(|a| a.starts_with("--")).collect();
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let known = flags.iter().all(|f| *f == "--color" || *f == "--bytecode");
    if !known || flags.len() > 1 || paths.len() != 1 || !paths[0].ends_with(".f") {
        eprintln!("usage: fabric [--color | --bytecode] file.f");
        std::process::exit(1);
    }
    let path = paths[0];
    let source = std::fs::read_to_string(path).unwrap_or_else(|error| {
        eprintln!("{path}: {error}");
        std::process::exit(1);
    });
    let source = source.trim_start_matches('\u{feff}');
    if flags.iter().any(|f| *f == "--color") {
        print!("{}", color(source));
        return;
    }
    let result = compile(source).and_then(|(code, functions)| {
        if !flags.is_empty() {
            let mut names: Vec<&String> = functions.keys().collect();
            names.sort();
            for name in names {
                listing(name, &functions[name].code);
            }
            listing("main", &code);
            return Ok(());
        }
        let main = Task { frames: vec![Frame { code: Rc::new(code), at: 0, locals: None }], stack: Vec::new() };
        let mut machine = Machine { functions, globals: HashMap::new(), queue: BTreeMap::new(), order: 0, now: 0.0 };
        machine.resume(&mut { main }).map(|_| ())
    });
    if let Err((line, message)) = result {
        eprintln!("{path} line {line}: {message}");
        std::process::exit(1);
    }
}
