use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i128),
    Float(f64),
    Str(String),
    Char(i128),
    Punct(String),
}

impl Tok {
    pub fn is(&self, text: &str) -> bool {
        matches!(self, Tok::Punct(p) if p == text) || matches!(self, Tok::Ident(i) if i == text)
    }

    pub fn text(&self) -> String {
        match self {
            Tok::Ident(text) | Tok::Punct(text) => text.clone(),
            Tok::Int(value) => value.to_string(),
            Tok::Float(value) => format!("{value:?}"),
            Tok::Str(text) => format!("{text:?}"),
            Tok::Char(value) => format!("'{}'", char::from_u32(*value as u32).unwrap_or('?')),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub tok: Tok,
    pub file: usize,
    pub line: u32,
    pub export: bool,
}

const PUNCTUATORS: &[&str] = &[
    "...", "<<=", ">>=", "->", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
    "^=", "##", "+", "-", "*", "/", "%", "&", "|", "^", "~", "!", "<", ">", "=", "?", ":", ";", ",", ".", "(", ")", "[", "]", "{", "}", "#",
    "\\", "@", "$", "`",
];

fn escape(chars: &mut std::iter::Peekable<std::str::Chars>) -> i128 {
    match chars.next() {
        Some('n') => 10,
        Some('t') => 9,
        Some('r') => 13,
        Some('0'..='7') => 0,
        Some('a') => 7,
        Some('b') => 8,
        Some('f') => 12,
        Some('v') => 11,
        Some('x') => {
            let mut value = 0i128;
            while let Some(digit) = chars.peek().and_then(|c| c.to_digit(16)) {
                value = value * 16 + i128::from(digit);
                chars.next();
            }
            value
        }
        Some(other) => other as i128,
        None => 0,
    }
}

pub fn tokenize(line: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_alphanumeric() || c == '_' {
                    word.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if matches!(chars.peek(), Some('"') | Some('\'')) && matches!(word.as_str(), "L" | "u" | "U" | "u8") {
                continue;
            }
            out.push(Tok::Ident(word));
        } else if c.is_ascii_digit() {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                let exponent_sign = (c == '+' || c == '-')
                    && word.chars().last().is_some_and(|l| matches!(l, 'e' | 'E' | 'p' | 'P'))
                    && !word.starts_with("0x")
                    || ((c == '+' || c == '-') && word.starts_with("0x") && word.ends_with(['p', 'P']));
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' || exponent_sign {
                    word.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            out.push(number(&word)?);
        } else if c == '"' {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some('\\') => {
                        let value = escape(&mut chars);
                        text.push(char::from_u32(value as u32).unwrap_or('?'));
                    }
                    Some(other) => text.push(other),
                    None => return Err("unterminated string literal".into()),
                }
            }
            out.push(Tok::Str(text));
        } else if c == '\'' {
            chars.next();
            let mut value = 0i128;
            loop {
                match chars.next() {
                    Some('\'') => break,
                    Some('\\') => value = value * 256 + escape(&mut chars),
                    Some(other) => value = value * 256 + other as i128,
                    None => return Err("unterminated character literal".into()),
                }
            }
            out.push(Tok::Char(value));
        } else {
            let rest: String = chars.clone().take(3).collect();
            let found = PUNCTUATORS.iter().find(|p| rest.starts_with(**p)).ok_or_else(|| format!("unexpected character `{c}`"))?;
            for _ in 0..found.len() {
                chars.next();
            }
            out.push(Tok::Punct((*found).to_string()));
        }
    }
    Ok(out)
}

fn number(word: &str) -> Result<Tok, String> {
    let lower = word.to_ascii_lowercase();
    let is_hex = lower.starts_with("0x");
    let is_float = !is_hex && (lower.contains('.') || lower.contains('e')) || (is_hex && lower.contains('p'));
    if is_float {
        let trimmed = lower.trim_end_matches(['f', 'l']);
        return trimmed.parse::<f64>().map(Tok::Float).map_err(|_| format!("bad number `{word}`"));
    }
    let digits = lower.trim_end_matches(['u', 'l']);
    let value = if let Some(hex) = digits.strip_prefix("0x") {
        i128::from_str_radix(hex, 16)
    } else if let Some(bin) = digits.strip_prefix("0b") {
        i128::from_str_radix(bin, 2)
    } else if digits.len() > 1 && digits.starts_with('0') {
        i128::from_str_radix(&digits[1..], 8)
    } else {
        digits.parse::<i128>()
    };
    value.map(Tok::Int).map_err(|_| format!("bad number `{word}`"))
}

#[derive(Clone, Debug)]
struct Macro {
    params: Option<Vec<String>>,
    variadic: bool,
    body: Vec<Tok>,
    builtin: bool,
    export: bool,
}

pub struct Options {
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<(String, String)>,
}

pub struct Output {
    pub items: Vec<Item>,
    pub files: Vec<PathBuf>,
    pub macros: Vec<(String, Vec<Tok>)>,
    pub known: Vec<(String, Vec<Tok>)>,
    pub pragmas: Vec<(usize, Option<u32>)>,
    pub notes: Vec<String>,
}

struct Cond {
    parent_active: bool,
    taken: bool,
    active: bool,
}

struct Pre<'a> {
    options: &'a Options,
    macros: HashMap<String, Macro>,
    order: Vec<String>,
    files: Vec<PathBuf>,
    exported: Vec<bool>,
    once: HashSet<PathBuf>,
    items: Vec<Item>,
    notes: Vec<String>,
    pragmas: Vec<(usize, Option<u32>)>,
    pack_stack: Vec<Option<u32>>,
}

fn logical_lines(text: &str) -> Vec<(u32, String)> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut start = 1u32;
    let mut in_comment = false;
    let mut number = 0u32;
    for raw in text.lines() {
        number += 1;
        if current.is_empty() {
            start = number;
        }
        let mut line = String::new();
        let mut chars = raw.chars().peekable();
        let mut in_string: Option<char> = None;
        while let Some(c) = chars.next() {
            if in_comment {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    in_comment = false;
                    line.push(' ');
                }
                continue;
            }
            if let Some(quote) = in_string {
                line.push(c);
                if c == '\\' {
                    if let Some(next) = chars.next() {
                        line.push(next);
                    }
                } else if c == quote {
                    in_string = None;
                }
                continue;
            }
            match c {
                '/' if chars.peek() == Some(&'/') => break,
                '/' if chars.peek() == Some(&'*') => {
                    chars.next();
                    in_comment = true;
                    line.push(' ');
                }
                '"' | '\'' => {
                    in_string = Some(c);
                    line.push(c);
                }
                _ => line.push(c),
            }
        }
        if let Some(stripped) = line.strip_suffix('\\') {
            current.push_str(stripped);
            current.push(' ');
            continue;
        }
        current.push_str(&line);
        lines.push((start, std::mem::take(&mut current)));
    }
    if !current.is_empty() {
        lines.push((start, current));
    }
    lines
}

impl<'a> Pre<'a> {
    fn define(&mut self, name: &str, mac: Macro) {
        if !self.macros.contains_key(name) {
            self.order.push(name.to_string());
        }
        self.macros.insert(name.to_string(), mac);
    }

    fn predefine(&mut self) {
        let one = vec![Tok::Int(1)];
        for name in ["__STDC__", "FABRIC_BIND", "__STDC_HOSTED__"] {
            self.define(name, Macro { params: None, variadic: false, body: one.clone(), builtin: true, export: false });
        }
        self.define("__STDC_VERSION__", Macro { params: None, variadic: false, body: vec![Tok::Int(201112)], builtin: true, export: false });
        let mut flags: Vec<&str> = Vec::new();
        if cfg!(target_os = "linux") {
            flags.extend(["__linux__", "__unix__", "linux"]);
        }
        if cfg!(target_os = "macos") {
            flags.extend(["__APPLE__", "__MACH__", "__unix__"]);
        }
        if cfg!(windows) {
            flags.extend(["_WIN32"]);
            if cfg!(target_pointer_width = "64") {
                flags.push("_WIN64");
            }
        }
        if cfg!(target_arch = "x86_64") {
            flags.extend(["__x86_64__", "__x86_64", "__amd64__"]);
        }
        if cfg!(target_arch = "aarch64") {
            flags.push("__aarch64__");
        }
        if cfg!(all(target_pointer_width = "64", not(windows))) {
            flags.push("__LP64__");
            flags.push("_LP64");
        }
        for name in flags {
            self.define(name, Macro { params: None, variadic: false, body: one.clone(), builtin: true, export: false });
        }
        for (name, value) in &self.options.defines {
            let body = tokenize(value).unwrap_or_else(|_| one.clone());
            let body = if value.is_empty() { one.clone() } else { body };
            self.define(name, Macro { params: None, variadic: false, body, builtin: true, export: false });
        }
    }

    fn find_include(&self, name: &str, quoted: bool, from: &Path) -> Option<(PathBuf, bool)> {
        if quoted {
            let local = from.parent().unwrap_or(Path::new("")).join(name);
            if local.is_file() {
                let export = !self.options.system_includes.iter().any(|dir| local.starts_with(dir));
                return Some((local, export));
            }
        }
        for dir in &self.options.includes {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some((candidate, true));
            }
        }
        for dir in &self.options.system_includes {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some((candidate, false));
            }
        }
        None
    }

    fn file(&mut self, path: &Path, export: bool, depth: usize) -> Result<(), String> {
        if depth > 64 {
            return Err(format!("{}: includes are nested too deeply", path.display()));
        }
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if self.once.contains(&canonical) {
            return Ok(());
        }
        let text = fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let file = self.files.len();
        self.files.push(path.to_path_buf());
        self.exported.push(export);
        let mut stack: Vec<Cond> = Vec::new();
        let mut active = true;
        let lines = logical_lines(&text);
        let mut carry: Vec<Tok> = Vec::new();
        let mut carry_line = 0u32;
        for (number, line) in lines {
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix('#') {
                if !carry.is_empty() {
                    self.emit(std::mem::take(&mut carry), file, carry_line, export);
                }
                self.directive(rest.trim(), path, file, number, depth, &mut stack, &mut active, &canonical, export)
                    .map_err(|error| format!("{}:{number}: {error}", path.display()))?;
                continue;
            }
            if !active || trimmed.is_empty() {
                continue;
            }
            let mut tokens = match tokenize(&line) {
                Ok(tokens) => tokens,
                Err(error) => {
                    self.notes.push(format!("{}:{number}: skipped a line: {error}", path.display()));
                    continue;
                }
            };
            if carry.is_empty() {
                carry_line = number;
            }
            carry.append(&mut tokens);
            if self.incomplete_call(&carry) {
                continue;
            }
            self.emit(std::mem::take(&mut carry), file, carry_line, export);
        }
        if !carry.is_empty() {
            self.emit(carry, file, carry_line, export);
        }
        if !stack.is_empty() {
            return Err(format!("{}: unterminated #if", path.display()));
        }
        Ok(())
    }

    fn emit(&mut self, tokens: Vec<Tok>, file: usize, line: u32, export: bool) {
        for tok in self.expand(tokens, &mut Vec::new(), 0) {
            self.items.push(Item { tok, file, line, export });
        }
    }

    fn incomplete_call(&self, tokens: &[Tok]) -> bool {
        let mut index = 0;
        while index < tokens.len() {
            if let Tok::Ident(name) = &tokens[index] {
                let function_like = self.macros.get(name).is_some_and(|m| m.params.is_some());
                if function_like && matches!(tokens.get(index + 1), Some(Tok::Punct(p)) if p == "(") {
                    let mut depth = 0;
                    let mut cursor = index + 1;
                    let mut closed = false;
                    while cursor < tokens.len() {
                        match &tokens[cursor] {
                            Tok::Punct(p) if p == "(" => depth += 1,
                            Tok::Punct(p) if p == ")" => {
                                depth -= 1;
                                if depth == 0 {
                                    closed = true;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        cursor += 1;
                    }
                    if !closed {
                        return true;
                    }
                    index = cursor;
                }
            }
            index += 1;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn directive(
        &mut self,
        text: &str,
        path: &Path,
        file: usize,
        line: u32,
        depth: usize,
        stack: &mut Vec<Cond>,
        active: &mut bool,
        canonical: &Path,
        export: bool,
    ) -> Result<(), String> {
        let (name, rest) = match text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            Some(index) => (&text[..index], text[index..].trim_start()),
            None => (text, ""),
        };
        match name {
            "if" | "ifdef" | "ifndef" => {
                let parent_active = *active;
                let value = if !parent_active {
                    false
                } else if name == "if" {
                    self.condition(rest)?
                } else {
                    let defined = self.macros.contains_key(rest.split_whitespace().next().unwrap_or(""));
                    defined == (name == "ifdef")
                };
                stack.push(Cond { parent_active, taken: value, active: value });
                *active = parent_active && value;
            }
            "elif" => {
                let top = stack.last_mut().ok_or("#elif without #if")?;
                if top.taken || !top.parent_active {
                    top.active = false;
                } else {
                    let parent = top.parent_active;
                    let value = if parent { self.condition(rest)? } else { false };
                    let top = stack.last_mut().ok_or("#elif without #if")?;
                    top.taken = value;
                    top.active = value;
                }
                let top = stack.last().ok_or("#elif without #if")?;
                *active = top.parent_active && top.active;
            }
            "else" => {
                let top = stack.last_mut().ok_or("#else without #if")?;
                top.active = !top.taken;
                top.taken = true;
                *active = top.parent_active && top.active;
            }
            "endif" => {
                let top = stack.pop().ok_or("#endif without #if")?;
                *active = top.parent_active;
            }
            _ if !*active => {}
            "define" => self.define_directive(rest, export)?,
            "undef" => {
                let target = rest.split_whitespace().next().unwrap_or("");
                self.macros.remove(target);
            }
            "include" => {
                let (target, quoted) = if let Some(inner) = rest.strip_prefix('"') {
                    (inner.split('"').next().unwrap_or("").to_string(), true)
                } else if let Some(inner) = rest.strip_prefix('<') {
                    (inner.split('>').next().unwrap_or("").to_string(), false)
                } else {
                    let expanded = self.expand(tokenize(rest)?, &mut Vec::new(), 0);
                    match expanded.first() {
                        Some(Tok::Str(text)) => (text.clone(), true),
                        _ => return Ok(()),
                    }
                };
                match self.find_include(&target, quoted, path) {
                    Some((found, found_export)) => self.file(&found, found_export && export, depth + 1)?,
                    None => self.notes.push(format!("{}:{line}: include `{target}` not found, ignored", path.display())),
                }
            }
            "pragma" => {
                let words: Vec<&str> = rest.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',').filter(|w| !w.is_empty()).collect();
                match words.as_slice() {
                    ["once", ..] => {
                        self.once.insert(canonical.to_path_buf());
                    }
                    ["pack", "push", value] | ["pack", "push", _, value] => {
                        self.pack_stack.push(self.current_pack());
                        self.pragmas.push((self.items.len(), value.parse().ok()));
                    }
                    ["pack", "push"] => {
                        self.pack_stack.push(self.current_pack());
                    }
                    ["pack", "pop", ..] => {
                        let previous = self.pack_stack.pop().flatten();
                        self.pragmas.push((self.items.len(), previous));
                    }
                    ["pack", value] => self.pragmas.push((self.items.len(), value.parse().ok())),
                    ["pack"] => self.pragmas.push((self.items.len(), None)),
                    _ => {}
                }
            }
            "error" => return Err(format!("#error {rest}")),
            _ => {}
        }
        let _ = file;
        Ok(())
    }

    fn current_pack(&self) -> Option<u32> {
        self.pragmas.last().and_then(|(_, value)| *value)
    }

    fn define_directive(&mut self, rest: &str, export: bool) -> Result<(), String> {
        let name_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
        let name = &rest[..name_end];
        if name.is_empty() {
            return Err("#define needs a name".into());
        }
        let after = &rest[name_end..];
        let (params, variadic, body_text) = if let Some(inner) = after.strip_prefix('(') {
            let close = inner.find(')').ok_or("missing `)` in macro parameters")?;
            let mut names = Vec::new();
            let mut variadic = false;
            for part in inner[..close].split(',') {
                let part = part.trim();
                if part == "..." {
                    variadic = true;
                } else if let Some(named) = part.strip_suffix("...") {
                    variadic = true;
                    names.push(named.trim().to_string());
                } else if !part.is_empty() {
                    names.push(part.to_string());
                }
            }
            (Some(names), variadic, &inner[close + 1..])
        } else {
            (None, false, after)
        };
        let body = tokenize(body_text.trim()).unwrap_or_default();
        self.define(name, Macro { params, variadic, body, builtin: false, export });
        Ok(())
    }

    fn condition(&mut self, text: &str) -> Result<bool, String> {
        let mut tokens = tokenize(text)?;
        let mut resolved = Vec::new();
        let mut index = 0;
        while index < tokens.len() {
            match &tokens[index] {
                Tok::Ident(word) if word == "defined" => {
                    let (name, advance) = match (tokens.get(index + 1), tokens.get(index + 2), tokens.get(index + 3)) {
                        (Some(Tok::Punct(open)), Some(Tok::Ident(name)), Some(Tok::Punct(close))) if open == "(" && close == ")" => (name.clone(), 4),
                        (Some(Tok::Ident(name)), _, _) => (name.clone(), 2),
                        _ => return Err("`defined` needs a macro name".into()),
                    };
                    resolved.push(Tok::Int(i128::from(self.macros.contains_key(&name))));
                    index += advance;
                }
                Tok::Ident(word) if word.starts_with("__has_") => {
                    index += 1;
                    if matches!(tokens.get(index), Some(Tok::Punct(p)) if p == "(") {
                        let mut depth = 0;
                        while index < tokens.len() {
                            if tokens[index].is("(") {
                                depth += 1;
                            } else if tokens[index].is(")") {
                                depth -= 1;
                                if depth == 0 {
                                    index += 1;
                                    break;
                                }
                            }
                            index += 1;
                        }
                    }
                    resolved.push(Tok::Int(0));
                }
                other => {
                    resolved.push(other.clone());
                    index += 1;
                }
            }
        }
        tokens = self.expand(resolved, &mut Vec::new(), 0);
        let mut parser = ExprParser { tokens: &tokens, at: 0, names: None };
        let value = parser.ternary()?;
        Ok(value.truthy())
    }

    fn expand(&self, tokens: Vec<Tok>, active: &mut Vec<String>, depth: usize) -> Vec<Tok> {
        if depth > 48 {
            return tokens;
        }
        let mut out = Vec::new();
        let mut index = 0;
        while index < tokens.len() {
            let Tok::Ident(name) = &tokens[index] else {
                out.push(tokens[index].clone());
                index += 1;
                continue;
            };
            let Some(mac) = self.macros.get(name).filter(|_| !active.contains(name)) else {
                out.push(tokens[index].clone());
                index += 1;
                continue;
            };
            match &mac.params {
                None => {
                    active.push(name.clone());
                    out.extend(self.expand(mac.body.clone(), active, depth + 1));
                    active.pop();
                    index += 1;
                }
                Some(params) => {
                    if !matches!(tokens.get(index + 1), Some(Tok::Punct(p)) if p == "(") {
                        out.push(tokens[index].clone());
                        index += 1;
                        continue;
                    }
                    let mut arguments: Vec<Vec<Tok>> = vec![Vec::new()];
                    let mut nesting = 0;
                    let mut cursor = index + 2;
                    let mut closed = false;
                    while cursor < tokens.len() {
                        let tok = &tokens[cursor];
                        if tok.is("(") && matches!(tok, Tok::Punct(_)) {
                            nesting += 1;
                        } else if tok.is(")") && matches!(tok, Tok::Punct(_)) {
                            if nesting == 0 {
                                closed = true;
                                break;
                            }
                            nesting -= 1;
                        } else if tok.is(",") && matches!(tok, Tok::Punct(_)) && nesting == 0 && !(mac.variadic && arguments.len() > params.len()) {
                            arguments.push(Vec::new());
                            cursor += 1;
                            continue;
                        }
                        arguments.last_mut().unwrap().push(tok.clone());
                        cursor += 1;
                    }
                    if !closed {
                        out.push(tokens[index].clone());
                        index += 1;
                        continue;
                    }
                    if params.is_empty() && arguments.len() == 1 && arguments[0].is_empty() {
                        arguments.clear();
                    }
                    let body = self.substitute(mac, params, &arguments, active, depth);
                    active.push(name.clone());
                    out.extend(self.expand(body, active, depth + 1));
                    active.pop();
                    index = cursor + 1;
                }
            }
        }
        out
    }

    fn substitute(&self, mac: &Macro, params: &[String], arguments: &[Vec<Tok>], active: &mut Vec<String>, depth: usize) -> Vec<Tok> {
        let lookup = |name: &str| -> Option<Vec<Tok>> {
            if let Some(position) = params.iter().position(|p| p == name) {
                return Some(arguments.get(position).cloned().unwrap_or_default());
            }
            if mac.variadic && (name == "__VA_ARGS__" || params.last().is_some_and(|p| p == name)) {
                let mut joined = Vec::new();
                for (index, part) in arguments.iter().enumerate().skip(params.len()) {
                    if index > params.len() {
                        joined.push(Tok::Punct(",".into()));
                    }
                    joined.extend(part.iter().cloned());
                }
                return Some(joined);
            }
            None
        };
        let mut out: Vec<Tok> = Vec::new();
        let body = &mac.body;
        let mut index = 0;
        while index < body.len() {
            match &body[index] {
                Tok::Punct(p) if p == "#" => {
                    if let Some(Tok::Ident(name)) = body.get(index + 1) {
                        if let Some(argument) = lookup(name) {
                            let text: Vec<String> = argument.iter().map(Tok::text).collect();
                            out.push(Tok::Str(text.join(" ")));
                            index += 2;
                            continue;
                        }
                    }
                    out.push(body[index].clone());
                    index += 1;
                }
                Tok::Punct(p) if p == "##" => {
                    let next = body.get(index + 1).cloned();
                    let right = match &next {
                        Some(Tok::Ident(name)) => lookup(name).unwrap_or_else(|| vec![Tok::Ident(name.clone())]),
                        Some(other) => vec![other.clone()],
                        None => Vec::new(),
                    };
                    if let (Some(left), Some(first)) = (out.pop(), right.first()) {
                        let glued = format!("{}{}", left.text(), first.text());
                        match tokenize(&glued) {
                            Ok(mut tokens) if !tokens.is_empty() => out.append(&mut tokens),
                            _ => {
                                out.push(left);
                                out.push(first.clone());
                            }
                        }
                        out.extend(right.into_iter().skip(1));
                    } else {
                        out.extend(right);
                    }
                    index += 2;
                }
                Tok::Ident(name) => {
                    let paste_next = matches!(body.get(index + 1), Some(Tok::Punct(p)) if p == "##");
                    match lookup(name) {
                        Some(argument) if paste_next => out.extend(argument),
                        Some(argument) => out.extend(self.expand(argument, active, depth + 1)),
                        None => out.push(body[index].clone()),
                    }
                    index += 1;
                }
                other => {
                    out.push(other.clone());
                    index += 1;
                }
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Num {
    Int(i128),
    Float(f64),
    Str(String),
}

impl Num {
    pub fn truthy(&self) -> bool {
        match self {
            Num::Int(value) => *value != 0,
            Num::Float(value) => *value != 0.0,
            Num::Str(_) => true,
        }
    }

    fn float(&self) -> Option<f64> {
        match self {
            Num::Int(value) => Some(*value as f64),
            Num::Float(value) => Some(*value),
            Num::Str(_) => None,
        }
    }
}

pub struct ExprParser<'a> {
    pub tokens: &'a [Tok],
    pub at: usize,
    pub names: Option<&'a dyn Fn(&str) -> Option<Num>>,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, text: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Punct(p)) if p == text) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    pub fn finished(&self) -> bool {
        self.at >= self.tokens.len()
    }

    pub fn ternary(&mut self) -> Result<Num, String> {
        let condition = self.binary(0)?;
        if self.eat("?") {
            let yes = self.ternary()?;
            if !self.eat(":") {
                return Err("expected `:` in conditional expression".into());
            }
            let no = self.ternary()?;
            return Ok(if condition.truthy() { yes } else { no });
        }
        Ok(condition)
    }

    fn level(op: &str) -> Option<u8> {
        Some(match op {
            "||" => 1,
            "&&" => 2,
            "|" => 3,
            "^" => 4,
            "&" => 5,
            "==" | "!=" => 6,
            "<" | ">" | "<=" | ">=" => 7,
            "<<" | ">>" => 8,
            "+" | "-" => 9,
            "*" | "/" | "%" => 10,
            _ => return None,
        })
    }

    fn binary(&mut self, minimum: u8) -> Result<Num, String> {
        let mut left = self.unary()?;
        loop {
            let Some(Tok::Punct(op)) = self.peek() else { break };
            let op = op.clone();
            let Some(level) = Self::level(&op) else { break };
            if level <= minimum {
                break;
            }
            self.at += 1;
            let right = self.binary(level)?;
            left = apply(&op, left, right)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Num, String> {
        match self.peek().cloned() {
            Some(Tok::Punct(op)) if matches!(op.as_str(), "-" | "+" | "!" | "~") => {
                self.at += 1;
                let value = self.unary()?;
                Ok(match (op.as_str(), value) {
                    ("-", Num::Int(v)) => Num::Int(-v),
                    ("-", Num::Float(v)) => Num::Float(-v),
                    ("+", v) => v,
                    ("!", v) => Num::Int(i128::from(!v.truthy())),
                    ("~", Num::Int(v)) => Num::Int(!v),
                    _ => return Err("bad operand".into()),
                })
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<Num, String> {
        match self.tokens.get(self.at).cloned() {
            Some(Tok::Int(value)) | Some(Tok::Char(value)) => {
                self.at += 1;
                Ok(Num::Int(value))
            }
            Some(Tok::Float(value)) => {
                self.at += 1;
                Ok(Num::Float(value))
            }
            Some(Tok::Str(mut text)) => {
                self.at += 1;
                while let Some(Tok::Str(more)) = self.tokens.get(self.at) {
                    text.push_str(more);
                    self.at += 1;
                }
                Ok(Num::Str(text))
            }
            Some(Tok::Ident(name)) => {
                self.at += 1;
                match self.names.and_then(|lookup| lookup(&name)) {
                    Some(value) => Ok(value),
                    None if self.names.is_none() => Ok(Num::Int(0)),
                    None => Err(format!("unknown name `{name}`")),
                }
            }
            Some(Tok::Punct(open)) if open == "(" => {
                self.at += 1;
                let value = self.ternary()?;
                if !self.eat(")") {
                    return Err("expected `)`".into());
                }
                Ok(value)
            }
            other => Err(format!("unexpected {}", other.map_or("end".to_string(), |t| format!("`{}`", t.text())))),
        }
    }
}

pub fn apply(op: &str, left: Num, right: Num) -> Result<Num, String> {
    if let (Num::Int(a), Num::Int(b)) = (&left, &right) {
        let (a, b) = (*a, *b);
        return Ok(Num::Int(match op {
            "||" => i128::from(a != 0 || b != 0),
            "&&" => i128::from(a != 0 && b != 0),
            "|" => a | b,
            "^" => a ^ b,
            "&" => a & b,
            "==" => i128::from(a == b),
            "!=" => i128::from(a != b),
            "<" => i128::from(a < b),
            ">" => i128::from(a > b),
            "<=" => i128::from(a <= b),
            ">=" => i128::from(a >= b),
            "<<" => a.checked_shl(b as u32).ok_or("shift out of range")?,
            ">>" => a.checked_shr(b as u32).ok_or("shift out of range")?,
            "+" => a.checked_add(b).ok_or("overflow")?,
            "-" => a.checked_sub(b).ok_or("overflow")?,
            "*" => a.checked_mul(b).ok_or("overflow")?,
            "/" => a.checked_div(b).ok_or("division by zero")?,
            "%" => a.checked_rem(b).ok_or("division by zero")?,
            _ => return Err(format!("unsupported operator `{op}`")),
        }));
    }
    let (Some(a), Some(b)) = (left.float(), right.float()) else {
        return Err("a string cannot be used in arithmetic".into());
    };
    Ok(match op {
        "+" => Num::Float(a + b),
        "-" => Num::Float(a - b),
        "*" => Num::Float(a * b),
        "/" => Num::Float(a / b),
        "==" => Num::Int(i128::from(a == b)),
        "!=" => Num::Int(i128::from(a != b)),
        "<" => Num::Int(i128::from(a < b)),
        ">" => Num::Int(i128::from(a > b)),
        "<=" => Num::Int(i128::from(a <= b)),
        ">=" => Num::Int(i128::from(a >= b)),
        "&&" => Num::Int(i128::from(a != 0.0 && b != 0.0)),
        "||" => Num::Int(i128::from(a != 0.0 || b != 0.0)),
        _ => return Err(format!("operator `{op}` needs whole numbers")),
    })
}

pub fn run(entry: &Path, options: &Options) -> Result<Output, String> {
    let mut pre = Pre {
        options,
        macros: HashMap::new(),
        order: Vec::new(),
        files: Vec::new(),
        exported: Vec::new(),
        once: HashSet::new(),
        items: Vec::new(),
        notes: Vec::new(),
        pragmas: Vec::new(),
        pack_stack: Vec::new(),
    };
    pre.predefine();
    pre.file(entry, true, 0)?;
    let macros = pre
        .order
        .iter()
        .filter_map(|name| pre.macros.get(name).filter(|m| !m.builtin && m.export && m.params.is_none()).map(|m| (name.clone(), m.body.clone())))
        .collect();
    let macro_names: Vec<String> = pre.macros.iter().filter(|(_, m)| m.params.is_some()).map(|(name, _)| name.clone()).collect();
    let mut notes = pre.notes;
    if !macro_names.is_empty() {
        notes.push(format!("{} function-like macro(s) are not exported", macro_names.len()));
    }
    let known = pre.macros.iter().filter(|(_, m)| m.params.is_none()).map(|(name, m)| (name.clone(), m.body.clone())).collect();
    Ok(Output { items: pre.items, files: pre.files, macros, known, pragmas: pre.pragmas, notes })
}

pub fn expand_body(output_macros: &HashMap<String, Vec<Tok>>, tokens: &[Tok], depth: usize) -> Vec<Tok> {
    if depth > 16 {
        return tokens.to_vec();
    }
    let mut out = Vec::new();
    for tok in tokens {
        match tok {
            Tok::Ident(name) => match output_macros.get(name) {
                Some(body) => out.extend(expand_body(output_macros, body, depth + 1)),
                None => out.push(tok.clone()),
            },
            other => out.push(other.clone()),
        }
    }
    out
}
