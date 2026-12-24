use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::ast::Item;
use crate::diag::Severity;
use crate::driver::{compile, Build, Source};
use crate::lexer::{lex, Token, TokenKind, KEYWORDS};
use crate::natives::NATIVES;
use crate::project::{collect_sources, find_root};
use crate::span::{SourceMap, Span};
use crate::verify::Linked;

struct Document {
    text: String,
}

struct Server {
    documents: HashMap<String, Document>,
    shutdown: bool,
}

pub fn uri_to_path(uri: &str) -> PathBuf {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let mut bytes = Vec::new();
    let input = raw.as_bytes();
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%' && index + 2 < input.len() {
            if let Ok(value) = u8::from_str_radix(&raw[index + 1..index + 3], 16) {
                bytes.push(value);
                index += 3;
                continue;
            }
        }
        bytes.push(input[index]);
        index += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

fn path_to_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn position(map: &SourceMap, span: Span, end: bool) -> Value {
    let at = if end { map.locate_end(span) } else { map.locate(span) };
    json!({ "line": at.line.saturating_sub(1), "character": at.column.saturating_sub(1) })
}

fn range(map: &SourceMap, span: Span) -> Value {
    json!({ "start": position(map, span, false), "end": position(map, span, true) })
}

fn offset_of(text: &str, line: usize, character: usize) -> usize {
    let mut offset = 0;
    for (index, content) in text.split_inclusive('\n').enumerate() {
        if index == line {
            let column: usize = content.chars().take(character).map(char::len_utf8).sum();
            return offset + column.min(content.trim_end_matches(['\n', '\r']).len());
        }
        offset += content.len();
    }
    text.len()
}

fn analyse(path: &Path, text: &str) -> (SourceMap, Build) {
    let mut map = SourceMap::new();
    let in_project = path.parent().and_then(find_root).is_some();
    let is_module = path.file_name().and_then(|name| name.to_str()) == Some("lib.f");
    let sources = if in_project && !is_module {
        collect_sources(path, text).unwrap_or_else(|_| vec![Source::new(path.display().to_string(), text)])
    } else {
        vec![Source::new(path.display().to_string(), text)]
    };
    let build = compile(&mut map, sources, None, &Linked::new());
    (map, build)
}

fn word_at(tokens: &[Token], text: &str, offset: usize) -> Option<(usize, String)> {
    let found = tokens.iter().position(|token| {
        matches!(token.kind, TokenKind::Name | TokenKind::Var) && (token.span.start as usize) <= offset && offset <= token.span.end as usize
    })?;
    if tokens[found].kind == TokenKind::Var {
        return Some((found, tokens[found].text(text).to_string()));
    }
    let mut start = found;
    while start >= 2 && tokens[start - 1].text(text) == "::" && tokens[start - 2].kind == TokenKind::Name {
        start -= 2;
    }
    let mut end = found;
    while end + 2 < tokens.len() && tokens[end + 1].text(text) == "::" && tokens[end + 2].kind == TokenKind::Name {
        end += 2;
    }
    let mut full = String::new();
    for token in &tokens[start..=end] {
        full.push_str(token.text(text));
    }
    let mut upto = String::new();
    for token in &tokens[start..=found] {
        upto.push_str(token.text(text));
    }
    let known = |name: &str| NATIVES.iter().any(|native| native.name == name);
    Some((found, if known(&full) || !known(&upto) { full } else { upto }))
}

fn native_signature(name: &str) -> Option<String> {
    let native = NATIVES.iter().find(|native| native.name == name)?;
    let params: Vec<String> = native
        .params
        .iter()
        .map(|param| if param.label_only { format!("->{}: {}", param.name, param.ty) } else { format!("{}: {}", param.name, param.ty) })
        .collect();
    let rest = if native.rest { ", ..." } else { "" };
    Some(format!("{name}({}{rest}) -> {}", params.join(", "), native.ret))
}

struct Declaration {
    path: PathBuf,
    line: usize,
    column: usize,
    signature: String,
    docs: String,
}

fn declarations(build: &Build, map: &SourceMap) -> HashMap<String, Declaration> {
    let mut found = HashMap::new();
    for module in &build.ast.modules {
        let path = PathBuf::from(&module.name);
        let text = map.get(module.file).map(|file| file.text.as_str()).unwrap_or("");
        let docs = crate::doc::entries(text);
        for item in &module.items {
            let (name, span) = match item {
                Item::Function(function) => (function.name.joined(), function.name.span),
                Item::Struct(definition) => (definition.name.name.clone(), definition.name.span),
                Item::Enum(definition) => (definition.name.name.clone(), definition.name.span),
                _ => continue,
            };
            let at = map.locate(span);
            let documented = docs.iter().find(|entry| entry.line == at.line);
            found.insert(
                name,
                Declaration {
                    path: path.clone(),
                    line: at.line.saturating_sub(1),
                    column: at.column.saturating_sub(1),
                    signature: documented.map(|entry| entry.signature.clone()).unwrap_or_default(),
                    docs: documented.map(|entry| entry.docs.join("\n")).unwrap_or_default(),
                },
            );
            if let Item::Enum(definition) = item {
                for variant in &definition.variants {
                    let at = map.locate(variant.name.span);
                    found.insert(
                        format!("{}::{}", definition.name.name, variant.name.name),
                        Declaration {
                            path: path.clone(),
                            line: at.line.saturating_sub(1),
                            column: at.column.saturating_sub(1),
                            signature: format!("{}::{}", definition.name.name, variant.name.name),
                            docs: String::new(),
                        },
                    );
                }
            }
        }
    }
    found
}

fn variable_definition(tokens: &[Token], text: &str, index: usize, build: &Build, map: &SourceMap, path: &Path) -> Option<(usize, usize)> {
    let name = tokens[index].text(text);
    let cursor = tokens[index].span.start;
    let region = build
        .ast
        .modules
        .iter()
        .filter(|module| map.name(module.file) == path.display().to_string())
        .flat_map(|module| module.items.iter())
        .find_map(|item| match item {
            Item::Function(function) if function.span.start <= cursor && cursor <= function.span.end => Some((function.span.start, function.span.end)),
            _ => None,
        })
        .unwrap_or((0, u32::MAX));
    tokens
        .iter()
        .find(|token| token.kind == TokenKind::Var && token.text(text) == name && token.span.start >= region.0 && token.span.end <= region.1)
        .map(|token| {
            let before = &text[..token.span.start as usize];
            let line = before.matches('\n').count();
            let column = before.rsplit('\n').next().map_or(0, |last| last.chars().count());
            (line, column)
        })
}

impl Server {
    fn diagnostics(&self, uri: &str) -> Value {
        let path = uri_to_path(uri);
        let Some(document) = self.documents.get(uri) else {
            return json!({ "uri": uri, "diagnostics": [] });
        };
        let (map, build) = analyse(&path, &document.text);
        let name = path.display().to_string();
        let items: Vec<Value> = build
            .diags
            .items()
            .iter()
            .filter(|item| map.name(item.span.file) == name)
            .map(|item| {
                let mut message = item.message.clone();
                for note in &item.notes {
                    message.push_str(&format!("\n{note}"));
                }
                json!({
                    "range": range(&map, item.span),
                    "severity": if item.severity == Severity::Error { 1 } else { 2 },
                    "code": item.code,
                    "source": "fabric",
                    "message": message,
                })
            })
            .collect();
        json!({ "uri": uri, "diagnostics": items })
    }

    fn definition(&self, params: &Value) -> Value {
        let (uri, line, character) = match target(params) {
            Some(found) => found,
            None => return Value::Null,
        };
        let Some(document) = self.documents.get(&uri) else { return Value::Null };
        let path = uri_to_path(&uri);
        let tokens = lex(0, &document.text);
        let offset = offset_of(&document.text, line, character);
        let Some((index, word)) = word_at(&tokens, &document.text, offset) else { return Value::Null };
        let (map, build) = analyse(&path, &document.text);
        if tokens[index].kind == TokenKind::Var {
            return match variable_definition(&tokens, &document.text, index, &build, &map, &path) {
                Some((line, column)) => location(&uri, line, column, tokens[index].span.end as usize - tokens[index].span.start as usize),
                None => Value::Null,
            };
        }
        let declared = declarations(&build, &map);
        match declared.get(&word) {
            Some(found) if found.path.is_file() || found.path == path => {
                location(&path_to_uri(&found.path), found.line, found.column, word.len())
            }
            _ => Value::Null,
        }
    }

    fn hover(&self, params: &Value) -> Value {
        let Some((uri, line, character)) = target(params) else { return Value::Null };
        let Some(document) = self.documents.get(&uri) else { return Value::Null };
        let tokens = lex(0, &document.text);
        let offset = offset_of(&document.text, line, character);
        let Some((_, word)) = word_at(&tokens, &document.text, offset) else { return Value::Null };
        let text = if let Some(signature) = native_signature(&word) {
            format!("```fabric\n{signature}\n```")
        } else {
            let path = uri_to_path(&uri);
            let (map, build) = analyse(&path, &document.text);
            match declarations(&build, &map).get(&word) {
                Some(found) if !found.signature.is_empty() => format!("```fabric\n{}\n```\n{}", found.signature, found.docs),
                _ => return Value::Null,
            }
        };
        json!({ "contents": { "kind": "markdown", "value": text } })
    }

    fn completion(&self, params: &Value) -> Value {
        let Some((uri, line, character)) = target(params) else { return json!([]) };
        let Some(document) = self.documents.get(&uri) else { return json!([]) };
        let offset = offset_of(&document.text, line, character);
        let before = &document.text[..offset];
        let start = before
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':' || c == '$'))
            .map_or(0, |index| index + before[index..].chars().next().map_or(1, char::len_utf8));
        let prefix = &before[start..];
        let mut items: Vec<Value> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut push = |label: &str, kind: u32, detail: String, items: &mut Vec<Value>| {
            if label.starts_with(prefix) && seen.insert(label.to_string()) {
                items.push(json!({ "label": label, "kind": kind, "detail": detail }));
            }
        };
        if prefix.starts_with('$') {
            for token in lex(0, &document.text) {
                if token.kind == TokenKind::Var {
                    push(token.text(&document.text), 6, String::new(), &mut items);
                }
            }
        } else {
            for keyword in KEYWORDS {
                push(keyword, 14, String::new(), &mut items);
            }
            for native in NATIVES {
                push(native.name, 3, native_signature(native.name).unwrap_or_default(), &mut items);
            }
            let path = uri_to_path(&uri);
            let (map, build) = analyse(&path, &document.text);
            for (name, found) in declarations(&build, &map) {
                push(&name, 3, found.signature, &mut items);
            }
        }
        items.truncate(300);
        json!({ "isIncomplete": false, "items": items })
    }

    fn symbols(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let Some(document) = self.documents.get(uri) else { return json!([]) };
        let entries = crate::doc::entries(&document.text);
        let symbols: Vec<Value> = entries
            .iter()
            .map(|entry| {
                let kind = match entry.kind {
                    "def" => 12,
                    "struct" => 23,
                    _ => 10,
                };
                let line = entry.line.saturating_sub(1);
                let span = json!({ "start": { "line": line, "character": 0 }, "end": { "line": line, "character": entry.signature.len() } });
                json!({ "name": entry.name, "kind": kind, "range": span, "selectionRange": span })
            })
            .collect();
        json!(symbols)
    }
}

fn target(params: &Value) -> Option<(String, usize, usize)> {
    let uri = params["textDocument"]["uri"].as_str()?.to_string();
    let line = params["position"]["line"].as_u64()? as usize;
    let character = params["position"]["character"].as_u64()? as usize;
    Some((uri, line, character))
}

fn location(uri: &str, line: usize, column: usize, length: usize) -> Value {
    json!({
        "uri": uri,
        "range": {
            "start": { "line": line, "character": column },
            "end": { "line": line, "character": column + length },
        }
    })
}

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header).ok()? == 0 {
            return None;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0u8; length?];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn send(output: &mut impl Write, message: &Value) {
    let body = message.to_string();
    let _ = write!(output, "Content-Length: {}\r\n\r\n{body}", body.len());
    let _ = output.flush();
}

fn respond(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

impl Server {
    fn handle(&mut self, message: &Value) -> (Vec<Value>, bool) {
        let method = message["method"].as_str().unwrap_or("");
        let id = message.get("id").cloned();
        let params = &message["params"];
        let mut out = Vec::new();
        let mut exit = false;
        match method {
            "initialize" => out.push(respond(
                &id.unwrap_or(Value::Null),
                json!({
                    "capabilities": {
                        "textDocumentSync": 1,
                        "definitionProvider": true,
                        "hoverProvider": true,
                        "documentSymbolProvider": true,
                        "completionProvider": { "triggerCharacters": ["$", ":", "-"] },
                    },
                    "serverInfo": { "name": "fabric", "version": env!("CARGO_PKG_VERSION") },
                }),
            )),
            "initialized" => {}
            "shutdown" => {
                self.shutdown = true;
                out.push(respond(&id.unwrap_or(Value::Null), Value::Null));
            }
            "exit" => exit = true,
            "textDocument/didOpen" => {
                let item = &params["textDocument"];
                if let (Some(uri), Some(text)) = (item["uri"].as_str(), item["text"].as_str()) {
                    self.documents.insert(uri.to_string(), Document { text: text.to_string() });
                    out.push(json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": self.diagnostics(uri) }));
                }
            }
            "textDocument/didChange" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("").to_string();
                if let Some(text) = params["contentChanges"].as_array().and_then(|changes| changes.last()).and_then(|change| change["text"].as_str()) {
                    self.documents.insert(uri.clone(), Document { text: text.to_string() });
                    out.push(json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": self.diagnostics(&uri) }));
                }
            }
            "textDocument/didSave" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                if self.documents.contains_key(uri) {
                    out.push(json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": self.diagnostics(uri) }));
                }
            }
            "textDocument/didClose" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                self.documents.remove(uri);
                out.push(json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri, "diagnostics": [] } }));
            }
            "textDocument/definition" => out.push(respond(&id.unwrap_or(Value::Null), self.definition(params))),
            "textDocument/hover" => out.push(respond(&id.unwrap_or(Value::Null), self.hover(params))),
            "textDocument/completion" => out.push(respond(&id.unwrap_or(Value::Null), self.completion(params))),
            "textDocument/documentSymbol" => out.push(respond(&id.unwrap_or(Value::Null), self.symbols(params))),
            "textDocument/formatting" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                let result = match self.documents.get(uri) {
                    Some(document) => {
                        let formatted = crate::fmt::format_source(&document.text);
                        let lines = document.text.lines().count();
                        json!([{ "range": { "start": { "line": 0, "character": 0 }, "end": { "line": lines + 1, "character": 0 } }, "newText": formatted }])
                    }
                    None => json!([]),
                };
                out.push(respond(&id.unwrap_or(Value::Null), result));
            }
            _ => {
                if let Some(id) = id {
                    out.push(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method `{method}` is not supported") } }));
                }
            }
        }
        (out, exit)
    }
}

pub fn serve() -> i32 {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();
    let mut server = Server { documents: HashMap::new(), shutdown: false };
    while let Some(message) = read_message(&mut input) {
        let (replies, exit) = server.handle(&message);
        for reply in replies {
            send(&mut output, &reply);
        }
        if exit {
            return if server.shutdown { 0 } else { 1 };
        }
    }
    1
}

pub fn run_script(messages: &[Value]) -> Vec<Value> {
    let mut server = Server { documents: HashMap::new(), shutdown: false };
    let mut replies = Vec::new();
    for message in messages {
        let (out, exit) = server.handle(message);
        replies.extend(out);
        if exit {
            break;
        }
    }
    replies
}
