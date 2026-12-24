// custom compiler - trademarked by wudk

use crate::span::{FileId, Span};

pub const KEYWORDS: [&str; 17] = [
    "def", "end", "if", "else", "while", "return", "and", "or", "not", "true", "false", "nil",
    "use", "using", "as", "out", "emit",
];

pub const SYMBOLS: [&str; 37] = [
    "::", "->", ">>", "++", "--", "+=", "-=", "*=", "/=", "**", "//", "??", "==", "!~", "<=", ">=", "~",
    ":", "<", ">", "+", "-", "*", "/", "%", "(", ")", ",", "[", "]", ".", ";", "{", "}", "=", "!",
    "@",
];

pub const TYPE_TOKENS: [&str; 3] = ["$[string]", "$[number]", "$[bool]"];

pub const LIB_TOKENS: [&str; 8] = [
    "%lint", "%bind", "%crate", "%maid", "%task", "%sync", "%sched", "%drop",
];

pub fn is_keyword(text: &str) -> bool {
    KEYWORDS.contains(&text)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Comment,
    Str,
    Type,
    Var,
    Lib,
    Borrow,
    Number,
    Name,
    Symbol,
    Space,
    Newline,
    Bad,
}

impl TokenKind {
    pub fn is_trivia(self) -> bool {
        matches!(self, TokenKind::Comment | TokenKind::Space)
    }

    pub fn label(self) -> &'static str {
        match self {
            TokenKind::Comment => "comment",
            TokenKind::Str => "string",
            TokenKind::Type => "type",
            TokenKind::Var => "variable",
            TokenKind::Lib => "lib",
            TokenKind::Borrow => "borrow",
            TokenKind::Number => "number",
            TokenKind::Name => "name",
            TokenKind::Symbol => "symbol",
            TokenKind::Space => "space",
            TokenKind::Newline => "newline",
            TokenKind::Bad => "bad",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        source
            .get(self.span.start as usize..self.span.end as usize)
            .unwrap_or("")
    }
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn span_len(text: &str, test: impl Fn(char) -> bool) -> usize {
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

fn number_length(text: &str) -> usize {
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        let digits = span_len(rest, |c| c.is_ascii_hexdigit());
        if digits > 0 {
            return 2 + digits;
        }
    }
    let mut length = span_len(text, |c| c.is_ascii_digit());
    if let Some(rest) = text[length..].strip_prefix('.') {
        let decimals = span_len(rest, |c| c.is_ascii_digit());
        if decimals > 0 {
            length += decimals + 1;
        }
    }
    if let Some(rest) = text[length..].strip_prefix(['e', 'E']) {
        let sign = usize::from(rest.starts_with(['+', '-']));
        let digits = span_len(&rest[sign..], |c| c.is_ascii_digit());
        if digits > 0 {
            length += 1 + sign + digits;
        }
    }
    length
}

fn line_end(text: &str) -> usize {
    let mut end = text.find('\n').unwrap_or(text.len());
    if end > 0 && text.as_bytes()[end - 1] == b'\r' {
        end -= 1;
    }
    end
}

pub fn next_token(text: &str) -> (TokenKind, usize) {
    let first = text.chars().next().unwrap();

    if first == '\n' {
        return (TokenKind::Newline, 1);
    }
    if first == '\r' && text[1..].starts_with('\n') {
        return (TokenKind::Newline, 2);
    }
    if first.is_whitespace() {
        let mut length = 0;
        let mut iterator = text.char_indices().peekable();
        while let Some((index, c)) = iterator.next() {
            let crlf = c == '\r' && matches!(iterator.peek(), Some((_, '\n')));
            if !c.is_whitespace() || c == '\n' || crlf {
                break;
            }
            length = index + c.len_utf8();
        }
        return (TokenKind::Space, length);
    }
    if first == '^' {
        return (TokenKind::Comment, line_end(text));
    }
    if first == '"' {
        let mut escaped = false;
        for (index, character) in text[1..].char_indices() {
            if character == '\n' {
                break;
            }
            if escaped {
                escaped = false;
                continue;
            }
            if character == '\\' {
                escaped = true;
            } else if character == '"' {
                return (TokenKind::Str, index + 2);
            }
        }
        return (TokenKind::Bad, line_end(text));
    }
    for annotation in TYPE_TOKENS {
        if text.starts_with(annotation) {
            return (TokenKind::Type, annotation.len());
        }
    }
    if text.starts_with("$[") {
        let end = text.find(']').map(|index| index + 1).unwrap_or(2);
        return (if end > 2 && text[..end].ends_with(']') { TokenKind::Type } else { TokenKind::Bad }, end);
    }
    if first == '$' && text[1..].starts_with(|c: char| c.is_alphabetic() || c == '_') {
        let mut length = 1 + span_len(&text[1..], word);
        if let Some(rest) = text[length..].strip_prefix(".State") {
            if !rest.starts_with(word) {
                length += 6;
            }
        }
        return (TokenKind::Var, length);
    }
    for lib in LIB_TOKENS {
        if text.starts_with(lib) && !text[lib.len()..].starts_with(word) {
            return (TokenKind::Lib, lib.len());
        }
    }
    if let Some(length) = borrow_length(text) {
        return (TokenKind::Borrow, length);
    }
    if first.is_ascii_digit() {
        return (TokenKind::Number, number_length(text));
    }
    if first.is_alphabetic() || first == '_' {
        return (TokenKind::Name, span_len(text, word));
    }
    if let Some(symbol) = SYMBOLS.iter().find(|symbol| text.starts_with(**symbol)) {
        return (TokenKind::Symbol, symbol.len());
    }
    (TokenKind::Bad, first.len_utf8())
}

pub fn lex(file: FileId, source: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut offset = 0;
    while offset < source.len() {
        let (kind, length) = next_token(&source[offset..]);
        let length = length.max(1);
        tokens.push(Token {
            kind,
            span: Span::new(file, offset, offset + length),
        });
        offset += length;
    }
    tokens
}

pub fn decode_string(raw: &str) -> Result<String, String> {
    if raw.len() < 2 || !raw.starts_with('"') || !raw.ends_with('"') {
        return Err("invalid string literal".into());
    }

    let mut output = String::new();
    let mut chars = raw[1..raw.len() - 1].chars();

    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }

        let escaped = chars
            .next()
            .ok_or_else(|| "incomplete escape sequence".to_string())?;

        match escaped {
            'n' => output.push('\n'),
            'r' => output.push('\r'),
            't' => output.push('\t'),
            '0' => output.push('\0'),
            '\\' => output.push('\\'),
            '"' => output.push('"'),
            'u' => {
                if chars.next() != Some('{') {
                    return Err("expected '{' after \\u".into());
                }
                let mut digits = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) if c.is_ascii_hexdigit() => digits.push(c),
                        Some(_) => return Err("invalid Unicode escape".into()),
                        None => return Err("unterminated Unicode escape".into()),
                    }
                }
                if digits.is_empty() || digits.len() > 6 {
                    return Err("invalid Unicode code point".into());
                }
                let value = u32::from_str_radix(&digits, 16)
                    .map_err(|_| "invalid Unicode code point".to_string())?;
                let decoded = char::from_u32(value)
                    .ok_or_else(|| "invalid Unicode code point".to_string())?;
                output.push(decoded);
            }
            other => return Err(format!("unknown escape sequence \\{other}")),
        }
    }

    Ok(output)
}

#[cfg(test)]
mod operator_tests {
    use super::*;

    #[test]
    fn capability_binding_is_a_single_reserved_token() {
        assert_eq!(next_token(">>"), (TokenKind::Symbol, 2));
    }

    #[test]
    fn equality_remains_a_distinct_token() {
        assert_eq!(next_token("=="), (TokenKind::Symbol, 2));
    }

    #[test]
    fn hexadecimal_literal_is_one_number_token() {
        assert_eq!(next_token("0xFFFFFF"), (TokenKind::Number, 8));
        assert_eq!(next_token("0X1f,"), (TokenKind::Number, 4));
        assert_eq!(next_token("0x"), (TokenKind::Number, 1));
    }

    #[test]
    fn label_arrow_is_one_symbol() {
        assert_eq!(next_token("->x:1"), (TokenKind::Symbol, 2));
    }

    #[test]
    fn greater_than_remains_a_single_token() {
        assert_eq!(next_token(">"), (TokenKind::Symbol, 1));
    }
}
