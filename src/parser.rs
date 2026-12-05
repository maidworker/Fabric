// custom compiler - trademarked by wudk

use crate::ast::*;
use crate::diag::Diagnostics;
use crate::lexer::{decode_string, is_keyword, lex, Token, TokenKind};
use crate::span::{FileId, NodeId, Span};
use crate::types::{BinOp, Ty};

type PResult<T> = Result<T, ()>;

const LEVELS: [&[&str]; 7] = [
    &["or"],
    &["and"],
    &["??"],
    &["==", "~", "!~", "<", ">", "<=", ">="],
    &["+", "-"],
    &["*", "/", "//", "%"],
    &["**"],
];

const MAX_ERRORS: usize = 50;

enum Closer {
    End(Span),
    Else(Span),
    Eof,
}

pub fn parse_module(file: FileId, name: &str, source: &str, diags: &mut Diagnostics) -> Module {
    let tokens: Vec<Token> = lex(file, source)
        .into_iter()
        .filter(|token| !token.kind.is_trivia())
        .collect();

    let mut parser = Parser {
        source,
        file,
        tokens,
        pos: 0,
        diags,
        next_node: 0,
        prev_end: 0,
    };

    parser.report_lexical_errors();
    let items = parser.parse_items();

    Module {
        file,
        name: name.to_string(),
        items,
        span: Span::new(file, 0, source.len()),
    }
}

pub fn parse_expression_source(
    file: FileId,
    source: &str,
    diags: &mut Diagnostics,
) -> Option<Expr> {
    let tokens: Vec<Token> = lex(file, source)
        .into_iter()
        .filter(|token| !token.kind.is_trivia() && token.kind != TokenKind::Newline)
        .collect();
    let mut parser = Parser {
        source,
        file,
        tokens,
        pos: 0,
        diags,
        next_node: 0,
        prev_end: 0,
    };
    parser.report_lexical_errors();
    let expr = parser.parse_expr(0).ok()?;
    if parser.peek().is_some() {
        let _ = parser.unexpected::<()>("end of expression");
        return None;
    }
    Some(expr)
}

struct Parser<'s, 'd> {
    source: &'s str,
    file: FileId,
    tokens: Vec<Token>,
    pos: usize,
    diags: &'d mut Diagnostics,
    next_node: u32,
    prev_end: usize,
}

impl Parser<'_, '_> {
    fn node(&mut self) -> NodeId {
        let id = NodeId {
            file: self.file,
            index: self.next_node,
        };
        self.next_node += 1;
        id
    }

    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<Token> {
        self.tokens.get(self.pos + offset).copied()
    }

    fn text_of(&self, token: Token) -> &str {
        token.text(self.source)
    }

    fn peek_text(&self) -> Option<&str> {
        self.peek().map(|token| self.text_of(token))
    }

    fn peek_kind(&self) -> Option<TokenKind> {
        self.peek().map(|token| token.kind)
    }

    fn at_eol(&self) -> bool {
        matches!(self.peek_kind(), None | Some(TokenKind::Newline))
    }

    fn is(&self, text: &str) -> bool {
        self.is_at(0, text)
    }

    fn is_at(&self, offset: usize, text: &str) -> bool {
        match self.peek_at(offset) {
            Some(token) => {
                matches!(token.kind, TokenKind::Name | TokenKind::Symbol)
                    && self.text_of(token) == text
            }
            None => false,
        }
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.pos];
        self.pos += 1;
        if token.kind != TokenKind::Newline {
            self.prev_end = token.span.end as usize;
        }
        token
    }

    fn accept(&mut self, text: &str) -> Option<Token> {
        if self.is(text) { Some(self.bump()) } else { None }
    }

    fn here(&self) -> Span {
        match self.peek() {
            Some(token) if token.kind != TokenKind::Newline => token.span,
            _ => Span::new(self.file, self.prev_end, self.prev_end + 1),
        }
    }

    fn start(&self) -> usize {
        self.here().start as usize
    }

    fn span_from(&self, start: usize) -> Span {
        Span::new(self.file, start, self.prev_end.max(start))
    }

    fn describe_current(&self) -> String {
        match self.peek() {
            None => "end of file".to_string(),
            Some(token) if token.kind == TokenKind::Newline => "end of line".to_string(),
            Some(token) => format!("`{}`", self.text_of(token)),
        }
    }

    fn error_at<T>(&mut self, code: &'static str, span: Span, message: impl Into<String>) -> PResult<T> {
        self.diags.error(code, span, message);
        Err(())
    }

    fn unexpected<T>(&mut self, expected: &str) -> PResult<T> {
        if self.peek_kind() == Some(TokenKind::Bad) {
            return Err(());
        }
        let span = self.here();
        let message = format!("expected {expected}, found {}", self.describe_current());
        let assignment = self.is("=");
        let diagnostic = self.diags.error("E0101", span, message);
        if assignment {
            diagnostic.note("Fabric assigns with `==`, for example `$count == 1`");
        }
        Err(())
    }

    fn expect(&mut self, text: &str) -> PResult<Token> {
        match self.accept(text) {
            Some(token) => Ok(token),
            None => self.unexpected(&format!("`{text}`")),
        }
    }

    fn sync(&mut self) {
        while let Some(token) = self.peek() {
            self.pos += 1;
            if token.kind == TokenKind::Newline {
                break;
            }
        }
    }

    fn skip_to_eol(&mut self) {
        while !self.at_eol() {
            self.pos += 1;
        }
    }

    fn skip_newlines(&mut self) {
        while self.peek_kind() == Some(TokenKind::Newline) {
            self.pos += 1;
        }
    }

    fn finish_line(&mut self) -> PResult<()> {
        if self.at_eol() {
            if self.peek_kind() == Some(TokenKind::Newline) {
                self.pos += 1;
            }
            return Ok(());
        }
        let result = self.unexpected("end of line");
        self.skip_to_eol();
        result
    }

    fn report_lexical_errors(&mut self) {
        let bad: Vec<Token> = self
            .tokens
            .iter()
            .copied()
            .filter(|token| token.kind == TokenKind::Bad)
            .collect();
        for token in bad {
            let text = self.text_of(token).to_string();
            if text.starts_with('"') {
                self.diags
                    .error("E0002", token.span, "unterminated string literal")
                    .note("Fabric strings must end on the same line they start");
            } else if text.starts_with("$[") {
                self.diags
                    .error("E0004", token.span, format!("unknown type annotation `{text}`"))
                    .note("valid annotations are $[number], $[string], and $[bool]");
            } else if text == "$" {
                self.diags
                    .error("E0001", token.span, "unexpected character `$`")
                    .note("variables look like `$name`");
            } else {
                self.diags.error(
                    "E0001",
                    token.span,
                    format!("unexpected character `{text}`"),
                );
            }
        }
    }

    fn too_many_errors(&self) -> bool {
        self.diags.error_count() >= MAX_ERRORS
    }

    fn parse_items(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek().is_none() || self.too_many_errors() {
                break;
            }
            let start = self.here();
            if self.is("def") {
                match self.parse_function() {
                    Ok(Some(function)) => items.push(Item::Function(function)),
                    Ok(None) => {}
                    Err(()) => self.sync(),
                }
            } else if self.is("use") || self.is("using") || self.is("*") {
                match self.parse_import() {
                    Ok(import) => items.push(Item::Import(import)),
                    Err(()) => self.sync(),
                }
            } else if self.is("end") || self.is("else") {
                let word = self.peek_text().unwrap_or("end").to_string();
                let _ = self.error_at::<()>(
                    "E0102",
                    start,
                    format!("`{word}` without an open block"),
                );
                self.sync();
            } else {
                match self.parse_statement() {
                    Ok(stmt) => items.push(Item::Stmt(stmt)),
                    Err(()) => self.sync(),
                }
            }
        }
        items
    }

    fn parse_block(&mut self) -> (Block, Closer) {
        let start = self.start();
        let mut stmts = Vec::new();
        let closer = loop {
            self.skip_newlines();
            if self.peek().is_none() || self.too_many_errors() {
                break Closer::Eof;
            }
            if self.is("end") {
                break Closer::End(self.bump().span);
            }
            if self.is("else") {
                break Closer::Else(self.bump().span);
            }
            if self.is("def") {
                let span = self.here();
                let _ = self.error_at::<()>("E0106", span, "def is only allowed at the top level");
                if self.parse_function().is_err() {
                    self.sync();
                }
                continue;
            }
            if self.is("use") || self.is("using") || self.is("*") {
                let span = self.here();
                let _ = self.error_at::<()>(
                    "E0106",
                    span,
                    "imports are only allowed at the top level",
                );
                if self.parse_import().is_err() {
                    self.sync();
                }
                continue;
            }
            match self.parse_statement() {
                Ok(stmt) => stmts.push(stmt),
                Err(()) => self.sync(),
            }
        };
        let span = self.span_from(start);
        (Block { stmts, span }, closer)
    }

    fn missing_end<T>(&mut self, opener: Span, what: &str) -> PResult<T> {
        self.diags
            .error("E0103", opener, format!("{what} is missing its `end`"))
            .mark_incomplete();
        Err(())
    }

    fn parse_header_expr(&mut self) -> (Expr, bool) {
        match self.parse_expr(0) {
            Ok(expr) => (expr, true),
            Err(()) => {
                let span = self.here();
                self.skip_to_eol();
                let id = self.node();
                (
                    Expr {
                        id,
                        span,
                        kind: ExprKind::Error,
                    },
                    false,
                )
            }
        }
    }

    fn finish_header(&mut self, header_ok: bool) {
        if header_ok {
            if self.expect(":").is_err() {
                self.skip_to_eol();
            } else if !self.at_eol() {
                let _ = self.unexpected::<()>("end of line");
                self.skip_to_eol();
            }
        }
        if self.peek_kind() == Some(TokenKind::Newline) {
            self.pos += 1;
        }
    }

    fn parse_statement(&mut self) -> PResult<Stmt> {
        let start = self.start();
        if self.is("if") {
            let opener = self.bump().span;
            let (cond, ok) = self.parse_header_expr();
            self.finish_header(ok);
            let (then_block, closer) = self.parse_block();
            let mut else_block = None;
            let mut closer = closer;
            if let Closer::Else(_) = closer {
                let ok = self.expect(":").is_ok();
                if !ok {
                    self.skip_to_eol();
                } else if !self.at_eol() {
                    let _ = self.unexpected::<()>("end of line");
                    self.skip_to_eol();
                }
                if self.peek_kind() == Some(TokenKind::Newline) {
                    self.pos += 1;
                }
                let (block, second) = self.parse_block();
                else_block = Some(block);
                closer = second;
            }
            match closer {
                Closer::End(_) => {
                    let _ = self.finish_line();
                }
                Closer::Else(span) => {
                    let _ = self.error_at::<()>("E0102", span, "unexpected `else` after `else`");
                    self.sync();
                }
                Closer::Eof => return self.missing_end(opener, "`if` block"),
            }
            return Ok(Stmt {
                span: self.span_from(start),
                kind: StmtKind::If {
                    cond,
                    then_block,
                    else_block,
                },
            });
        }
        if self.is("while") {
            let opener = self.bump().span;
            let (cond, ok) = self.parse_header_expr();
            self.finish_header(ok);
            let (body, closer) = self.parse_block();
            match closer {
                Closer::End(_) => {
                    let _ = self.finish_line();
                }
                Closer::Else(span) => {
                    let _ = self.error_at::<()>(
                        "E0102",
                        span,
                        "`else` is only valid inside an `if` block",
                    );
                    self.sync();
                }
                Closer::Eof => return self.missing_end(opener, "`while` block"),
            }
            return Ok(Stmt {
                span: self.span_from(start),
                kind: StmtKind::While { cond, body },
            });
        }
        self.parse_line(start)
    }

    fn parse_line(&mut self, start: usize) -> PResult<Stmt> {
        let mut lib = None;
        if self.peek_kind() == Some(TokenKind::Lib) {
            let token = self.bump();
            let name = &self.text_of(token)[1..];
            let (kind, legacy) = match name {
                "task" => (LibKind::Task, false),
                "sync" => (LibKind::Sync, false),
                "sched" => (LibKind::Sched, false),
                "drop" => (LibKind::Drop, false),
                "lint" => (LibKind::Task, true),
                "bind" => (LibKind::Sync, true),
                "crate" => (LibKind::Sched, true),
                _ => (LibKind::Drop, true),
            };
            lib = Some(Lib {
                kind,
                legacy,
                span: token.span,
            });
            self.expect(":")?;
        }

        let mut parts = Vec::new();
        loop {
            let mut part = self.parse_part()?;
            let joiner = if self.accept("::").is_some() {
                Some(Joiner::Chain)
            } else if self.accept("++").is_some() {
                Some(Joiner::Compose)
            } else {
                None
            };
            part.joiner = joiner;
            if let PartKind::Expr(expr) = &part.kind {
                if !expr.is_call() && joiner.is_none() && self.at_eol() {
                    let span = expr.span;
                    self.diags
                        .error("E0107", span, "a check needs `:: action` after it")
                        .note("a bare expression is a check; write `check :: action`, or call a function");
                    return Err(());
                }
            }
            parts.push(part);
            if joiner.is_none() {
                break;
            }
        }
        self.finish_line()?;
        Ok(Stmt {
            span: self.span_from(start),
            kind: StmtKind::Line(Line { lib, parts }),
        })
    }

    fn parse_varref(&mut self) -> VarRef {
        let token = self.bump();
        let text = self.text_of(token);
        let body = &text[1..];
        let (name, state) = match body.strip_suffix(".State") {
            Some(name) => (name.to_string(), true),
            None => (body.to_string(), false),
        };
        VarRef {
            id: self.node(),
            name,
            state,
            span: token.span,
        }
    }

    fn parse_part(&mut self) -> PResult<Part> {
        let start = self.start();

        let kind = if self.accept("out").is_some() {
            if self.at_eol() || self.is("::") {
                let span = self.span_from(start);
                return self.error_at("E0109", span, "out needs at least one operand");
            }
            let mut operands = Vec::new();
            loop {
                operands.push(self.parse_expr(0)?);
                if self.accept(",").is_none() {
                    break;
                }
            }
            PartKind::Out { operands }
        } else if self.accept("return").is_some() {
            let value = if self.at_eol() || self.is("::") {
                None
            } else {
                Some(self.parse_expr(0)?)
            };
            PartKind::Return { value }
        } else if self.is("++") || self.is("--") {
            let operator = self.bump();
            let delta = if self.text_of(operator) == "++" { 1 } else { -1 };
            if self.peek_kind() != Some(TokenKind::Var) {
                return self.unexpected("a $variable after `++` or `--`");
            }
            let target = self.parse_varref();
            PartKind::IncDec { target, delta }
        } else if self.peek_kind() == Some(TokenKind::Var) {
            let rewind = self.pos;
            let target = self.parse_varref();
            if self.is("++") || self.is("--") {
                let operator = self.bump();
                let delta = if self.text_of(operator) == "++" { 1 } else { -1 };
                PartKind::IncDec { target, delta }
            } else if let Some(op) = self.peek_compound() {
                self.bump();
                let value = self.parse_expr(0)?;
                PartKind::Compound { target, op, value }
            } else if self.peek_kind() == Some(TokenKind::Type) {
                let ty = self.parse_type_annotation()?;
                self.expect("==")?;
                let value = self.parse_expr(0)?;
                PartKind::Assign {
                    target,
                    ty: Some(ty),
                    value,
                }
            } else if self.is("==") && !target.state {
                self.bump();
                let value = self.parse_expr(0)?;
                PartKind::Assign {
                    target,
                    ty: None,
                    value,
                }
            } else if self.peek_kind() == Some(TokenKind::Borrow) {
                let token = self.bump();
                let acquire = self.text_of(token).ends_with('1');
                PartKind::Borrow { target, acquire }
            } else {
                self.pos = rewind;
                self.prev_end = self.tokens[rewind].span.start as usize;
                PartKind::Expr(self.parse_expr(0)?)
            }
        } else {
            PartKind::Expr(self.parse_expr(0)?)
        };

        Ok(Part {
            span: self.span_from(start),
            kind,
            joiner: None,
        })
    }

    fn peek_compound(&self) -> Option<BinOp> {
        match self.peek_text()? {
            "+=" => Some(BinOp::Add),
            "-=" => Some(BinOp::Sub),
            "*=" => Some(BinOp::Mul),
            "/=" => Some(BinOp::Div),
            _ => None,
        }
        .filter(|_| self.peek_kind() == Some(TokenKind::Symbol))
    }

    fn parse_type_annotation(&mut self) -> PResult<TypeAnn> {
        let token = self.bump();
        let text = self.text_of(token);
        let ty = Ty::from_annotation(&text[2..text.len() - 1]).unwrap_or(Ty::Any);
        Ok(TypeAnn {
            ty,
            span: token.span,
        })
    }

    fn parse_name(&mut self, what: &str) -> PResult<Ident> {
        match self.peek() {
            Some(token) if token.kind == TokenKind::Name => {
                let text = self.text_of(token).to_string();
                if is_keyword(&text) {
                    let span = token.span;
                    return self.error_at(
                        "E0105",
                        span,
                        format!("expected {what}, found keyword `{text}`"),
                    );
                }
                self.bump();
                Ok(Ident {
                    name: text,
                    span: token.span,
                })
            }
            _ => self.unexpected(what),
        }
    }

    fn parse_path(&mut self, allow_at: bool, stop_before_brace: bool) -> PResult<Path> {
        let start = self.start();
        let at = allow_at && self.accept("@").is_some();
        let mut segments = vec![self.parse_name("a name")?];
        while self.is("::") || self.is("--") || self.is(".") {
            if stop_before_brace && self.is("::") && self.is_at(1, "{") {
                break;
            }
            self.bump();
            segments.push(self.parse_name("a name after the namespace separator")?);
        }
        Ok(Path {
            segments,
            at,
            span: self.span_from(start),
        })
    }

    fn parse_function_header(
        &mut self,
    ) -> PResult<(Path, Vec<Param>, Option<TypeAnn>)> {
        self.bump();
        let name = self.parse_path(false, false)?;
        self.expect("(")?;
        let mut params = Vec::new();
        while self.accept(")").is_none() {
            if self.peek_kind() != Some(TokenKind::Var) {
                return self.unexpected("a `$parameter`");
            }
            let param_start = self.start();
            let token = self.bump();
            let text = self.text_of(token).to_string();
            if text.ends_with(".State") {
                return self.error_at(
                    "E0108",
                    token.span,
                    "parameters must be plain $variables",
                );
            }
            let ident = Ident {
                name: text[1..].to_string(),
                span: token.span,
            };
            let ty = if self.peek_kind() == Some(TokenKind::Type) {
                Some(self.parse_type_annotation()?)
            } else {
                None
            };
            params.push(Param {
                name: ident,
                ty,
                span: self.span_from(param_start),
            });
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        let ret = if self.accept("->").is_some() {
            if self.peek_kind() != Some(TokenKind::Type) {
                return self.unexpected("a return type such as `$[number]`");
            }
            Some(self.parse_type_annotation()?)
        } else {
            None
        };
        self.expect(":")?;
        if !self.at_eol() {
            self.unexpected::<()>("end of line")?;
        }
        Ok((name, params, ret))
    }

    fn parse_function(&mut self) -> PResult<Option<FunctionDef>> {
        let start = self.start();
        let opener = self.here();
        let header = self.parse_function_header();
        let header_ok = header.is_ok();
        if !header_ok {
            self.skip_to_eol();
        }
        if self.peek_kind() == Some(TokenKind::Newline) {
            self.pos += 1;
        }
        let (body, closer) = self.parse_block();
        let end = match closer {
            Closer::End(span) => {
                let _ = self.finish_line();
                span
            }
            Closer::Else(span) => {
                let _ = self.error_at::<()>(
                    "E0102",
                    span,
                    "`else` is only valid inside an `if` block",
                );
                self.sync();
                span
            }
            Closer::Eof => {
                if header_ok {
                    return self.missing_end(opener, "function body");
                }
                return Err(());
            }
        };
        match header {
            Ok((name, params, ret)) => Ok(Some(FunctionDef {
                span: self.span_from(start),
                name,
                params,
                ret,
                body,
                end,
            })),
            Err(()) => Ok(None),
        }
    }

    fn parse_import(&mut self) -> PResult<Import> {
        let start = self.start();
        let (style, legacy) = if self.accept("*").is_some() {
            if self.peek_text() != Some("put") {
                return self.unexpected("`put` after `*`");
            }
            self.bump();
            (ImportStyle::Legacy, true)
        } else if self.accept("use").is_some() {
            (ImportStyle::Use, false)
        } else {
            self.bump();
            (ImportStyle::Using, false)
        };

        if !legacy && self.peek_text() == Some("static") {
            self.bump();
        }

        let path = self.parse_path(true, true)?;

        if self.accept("=").is_some() {
            if path.segments.len() != 1 || path.at {
                return self.error_at(
                    "E0110",
                    path.span,
                    "an import alias must be a single name",
                );
            }
            let target = self.parse_path(true, false)?;
            self.accept(";");
            self.finish_import_line()?;
            return Ok(Import {
                span: self.span_from(start),
                style,
                decl: ImportDecl::Alias {
                    alias: path.segments[0].clone(),
                    target,
                },
            });
        }

        let mut items: Vec<ImportItem> = Vec::new();
        let mut namespace = None;
        let mut from = None;

        if self.accept("::").is_some() {
            self.expect("{")?;
            while self.accept("}").is_none() {
                let item_start = self.start();
                let item = self.parse_path(true, false)?;
                let alias = self.parse_import_alias()?;
                let mut segments = path.segments.clone();
                segments.extend(item.segments.iter().cloned());
                items.push(ImportItem {
                    path: Path {
                        segments,
                        at: item.at,
                        span: path.span.to(item.span),
                    },
                    alias,
                    span: self.span_from(item_start),
                });
                if !self.is("}") {
                    self.expect(",")?;
                }
            }
        } else if self.peek_text() == Some("from") {
            self.bump();
            from = Some(self.parse_path(false, false)?);
            items.push(ImportItem {
                span: path.span,
                path: path.clone(),
                alias: None,
            });
        } else if self.is("as") {
            let alias = self.parse_import_alias()?;
            items.push(ImportItem {
                span: path.span.to(alias.as_ref().map(|a| a.span).unwrap_or(path.span)),
                path: path.clone(),
                alias,
            });
        } else if legacy || style != ImportStyle::Using {
            items.push(ImportItem {
                span: path.span,
                path: path.clone(),
                alias: None,
            });
        } else {
            namespace = Some(path.clone());
        }

        while self.accept(",").is_some() {
            let item_start = self.start();
            let item = self.parse_path(true, false)?;
            let alias = self.parse_import_alias()?;
            items.push(ImportItem {
                path: item,
                alias,
                span: self.span_from(item_start),
            });
        }

        if self.peek_text() == Some("from") {
            self.bump();
            from = Some(self.parse_path(false, false)?);
        }

        self.accept(";");
        self.finish_import_line()?;

        let decl = match namespace {
            Some(path) => ImportDecl::Namespace(path),
            None => ImportDecl::Items { items, from },
        };
        Ok(Import {
            span: self.span_from(start),
            style,
            decl,
        })
    }

    fn finish_import_line(&mut self) -> PResult<()> {
        self.finish_line()
    }

    fn parse_import_alias(&mut self) -> PResult<Option<Ident>> {
        if self.accept("as").is_some() {
            Ok(Some(self.parse_name("an alias name")?))
        } else {
            Ok(None)
        }
    }

    fn mk(&mut self, kind: ExprKind, span: Span) -> Expr {
        Expr {
            id: self.node(),
            span,
            kind,
        }
    }

    fn parse_expr(&mut self, level: usize) -> PResult<Expr> {
        if level == 2 && self.is("not") {
            let start = self.start();
            self.bump();
            let operand = self.parse_expr(2)?;
            let span = self.span_from(start);
            return Ok(self.mk(
                ExprKind::Unary {
                    op: UnOp::Not,
                    operand: Box::new(operand),
                },
                span,
            ));
        }
        if level == LEVELS.len() {
            return self.parse_unary();
        }

        let start = self.start();
        let mut node = self.parse_expr(level + 1)?;

        loop {
            let Some(token) = self.peek() else { break };
            if !matches!(token.kind, TokenKind::Name | TokenKind::Symbol) {
                break;
            }
            let text = self.text_of(token).to_string();
            if !LEVELS[level].contains(&text.as_str()) {
                break;
            }
            self.bump();
            let right = if text == "**" {
                self.parse_expr(level)?
            } else {
                self.parse_expr(level + 1)?
            };
            let op = BinOp::from_symbol(&text).unwrap();
            let span = self.span_from(start);
            node = self.mk(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(node),
                    rhs: Box::new(right),
                },
                span,
            );
        }

        Ok(node)
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        let start = self.start();

        if self.accept("-").is_some() {
            let operand = self.parse_expr(LEVELS.len() - 1)?;
            let span = self.span_from(start);
            return Ok(self.mk(
                ExprKind::Unary {
                    op: UnOp::Neg,
                    operand: Box::new(operand),
                },
                span,
            ));
        }

        if self.is("++") || self.is("--") {
            let operator = self.bump();
            let delta = if self.text_of(operator) == "++" { 1 } else { -1 };
            if self.peek_kind() != Some(TokenKind::Var) {
                return self.unexpected("a $variable after `++` or `--`");
            }
            let target = self.parse_varref();
            let span = self.span_from(start);
            return Ok(self.mk(
                ExprKind::IncDec {
                    target,
                    delta,
                    prefix: true,
                },
                span,
            ));
        }

        let Some(token) = self.peek() else {
            return self.unexpected("an expression");
        };
        let text = self.text_of(token).to_string();

        let node = match token.kind {
            TokenKind::Number => {
                self.bump();
                let value = match text.parse::<f64>() {
                    Ok(value) if value.is_finite() => value,
                    Ok(_) => {
                        return self.error_at(
                            "E0005",
                            token.span,
                            "numeric literal is outside the supported range",
                        );
                    }
                    Err(_) => {
                        return self.error_at(
                            "E0005",
                            token.span,
                            format!("invalid number literal `{text}`"),
                        );
                    }
                };
                self.mk(ExprKind::Number(value), token.span)
            }
            TokenKind::Str => {
                self.bump();
                match decode_string(&text) {
                    Ok(decoded) => self.mk(ExprKind::Str(decoded), token.span),
                    Err(message) => return self.error_at("E0003", token.span, message),
                }
            }
            TokenKind::Var => {
                let var = self.parse_varref();
                let var_span = var.span;
                if !var.state && (self.is("++") || self.is("--")) {
                    let operator = self.bump();
                    let delta = if self.text_of(operator) == "++" { 1 } else { -1 };
                    let span = self.span_from(start);
                    self.mk(
                        ExprKind::IncDec {
                            target: var,
                            delta,
                            prefix: false,
                        },
                        span,
                    )
                } else {
                    self.mk(ExprKind::Var(var), var_span)
                }
            }
            TokenKind::Name if text == "true" => {
                self.bump();
                self.mk(ExprKind::Bool(true), token.span)
            }
            TokenKind::Name if text == "false" => {
                self.bump();
                self.mk(ExprKind::Bool(false), token.span)
            }
            TokenKind::Name if text == "nil" => {
                self.bump();
                self.mk(ExprKind::Nil, token.span)
            }
            TokenKind::Symbol if text == "(" => {
                self.bump();
                let inner = self.parse_expr(0)?;
                self.expect(")")?;
                let span = self.span_from(start);
                self.mk(ExprKind::Group(Box::new(inner)), span)
            }
            TokenKind::Name if !is_keyword(&text) => {
                let callee = self.parse_path(false, false)?;
                if !self.is("(") {
                    let span = callee.span;
                    let name = callee.joined();
                    self.diags
                        .error(
                            "E0104",
                            span,
                            format!("expected `(` after function name `{name}`"),
                        )
                        .note("variables are written with a `$`, for example `$value`");
                    return Err(());
                }
                self.bump();
                let mut args = Vec::new();
                while self.accept(")").is_none() {
                    args.push(self.parse_expr(0)?);
                    if !self.is(")") {
                        self.expect(",")?;
                    }
                }
                let span = self.span_from(start);
                self.mk(ExprKind::Call { callee, args }, span)
            }
            _ => {
                if token.kind == TokenKind::Symbol && text == "=" {
                    let span = token.span;
                    self.diags
                        .error("E0101", span, "unexpected `=`")
                        .note("Fabric assigns with `==`, for example `$count == 1`");
                    return Err(());
                }
                return self.unexpected("an expression");
            }
        };

        Ok(node)
    }
}
