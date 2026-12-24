use crate::lexer::{lex, Token, TokenKind};

fn is_symbol(token: &Token, source: &str, text: &str) -> bool {
    token.kind == TokenKind::Symbol && token.text(source) == text
}

fn split_lines(tokens: &[Token]) -> Vec<Vec<Token>> {
    let mut lines: Vec<Vec<Token>> = vec![Vec::new()];
    for token in tokens {
        if token.kind == TokenKind::Newline {
            lines.push(Vec::new());
        } else if let Some(line) = lines.last_mut() {
            line.push(*token);
        }
    }
    lines
}

fn render_line(tokens: &[Token], source: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<&Token> = None;
    let mut spaced = false;
    for token in tokens {
        if token.kind == TokenKind::Space {
            spaced = true;
            continue;
        }
        if let Some(before) = previous {
            let comma_before = is_symbol(token, source, ",");
            let needs_space = !comma_before && (spaced || is_symbol(before, source, ","));
            if needs_space {
                out.push(' ');
            }
        }
        out.push_str(token.text(source).trim_end_matches(['\r']));
        previous = Some(token);
        spaced = false;
    }
    out.trim_end().to_string()
}

pub fn format_source(source: &str) -> String {
    let tokens = lex(0, source);
    let lines = split_lines(&tokens);
    let mut out = String::new();
    let mut depth: i64 = 0;
    let mut brackets: i64 = 0;
    let mut blank_pending = false;
    let mut wrote_any = false;
    let mut after_open = false;
    for line in &lines {
        let meaningful: Vec<Token> = line.iter().copied().filter(|token| token.kind != TokenKind::Space).collect();
        if meaningful.is_empty() {
            if wrote_any && !after_open {
                blank_pending = true;
            }
            continue;
        }
        let mut leading_braces = 0;
        let mut leading_brackets = 0;
        for token in &meaningful {
            if is_symbol(token, source, "}") {
                leading_braces += 1;
            } else if is_symbol(token, source, ")") || is_symbol(token, source, "]") {
                leading_brackets += 1;
            } else {
                break;
            }
        }
        let closes_block = leading_braces > 0;
        let mut opens = 0i64;
        let mut closes = 0i64;
        let mut open_brackets = 0i64;
        for token in &meaningful {
            if token.kind != TokenKind::Symbol {
                continue;
            }
            match token.text(source) {
                "{" => opens += 1,
                "}" => closes += 1,
                "(" | "[" => open_brackets += 1,
                ")" | "]" => open_brackets -= 1,
                _ => {}
            }
        }
        let indent_depth = (depth - leading_braces.min(depth)).max(0);
        let continuation = if brackets - i64::from(leading_brackets) > 0 { 1 } else { 0 };
        if blank_pending && !closes_block {
            out.push('\n');
        }
        blank_pending = false;
        for _ in 0..(indent_depth + continuation) {
            out.push_str("    ");
        }
        out.push_str(&render_line(&meaningful_with_spaces(line), source));
        out.push('\n');
        wrote_any = true;
        depth = (depth + opens - closes).max(0);
        brackets = (brackets + open_brackets).max(0);
        let last = meaningful.last().map(|token| is_symbol(token, source, "{")).unwrap_or(false);
        after_open = last;
    }
    out
}

fn meaningful_with_spaces(line: &[Token]) -> Vec<Token> {
    let start = line.iter().position(|token| token.kind != TokenKind::Space).unwrap_or(line.len());
    let end = line.iter().rposition(|token| token.kind != TokenKind::Space).map_or(start, |index| index + 1);
    line[start..end].to_vec()
}

pub fn is_formatted(source: &str) -> bool {
    format_source(source) == source
}
