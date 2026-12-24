// custom compiler - trademarked by wudk

use crate::ast::*;
use crate::diag::Diagnostics;
use crate::lexer::{decode_string, is_keyword, lex, Token, TokenKind};
use crate::span::{FileId, NodeId, Span};
use crate::types::{BinOp, Scalar, Ty};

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
    Brace,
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
        pending: Vec::new(),
        lifted: Vec::new(),
        lambdas: 0,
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
        pending: Vec::new(),
        lifted: Vec::new(),
        lambdas: 0,
    };
    parser.report_lexical_errors();
    let expr = parser.parse_expr(0).ok()?;
    if parser.peek().is_some() {
        let _ = parser.unexpected::<()>("end of expression");
        return None;
    }
    Some(expr)
}

const ATTRIBUTES: &[&str] = &["export", "section", "entry", "interrupt", "panic_handler", "extern", "naked", "init", "unsafe", "packed", "align", "size", "abi", "indirect"];

struct Parser<'s, 'd> {
    source: &'s str,
    file: FileId,
    tokens: Vec<Token>,
    pos: usize,
    diags: &'d mut Diagnostics,
    next_node: u32,
    prev_end: usize,
    pending: Vec<Stmt>,
    lifted: Vec<FunctionDef>,
    lambdas: u32,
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
            diagnostic.note("use `==` for equality, `=` for ordinary assignment, and `>>` for capability binding");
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
        if self.is("else") {
            let span = self.here();
            let opens = self.line_opens_block();
            self.diags
                .error("E0102", span, "`else` without an open `if` body")
                .note("`else` follows the closing `}` of a braced `if` body on the same line; a single-statement `if` cannot have an `else`");
            self.recover_block(opens);
            return Err(());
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
                    .note("valid annotations are $[number], $[string], $[bool], $[io::Sink], $[ink::Window], $[brew::Frame], $[bridge::Lib], and $[fs::Dir]");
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
            let mut attrs: Vec<Attr> = Vec::new();
            while self.is("@") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Name) {
                match self.parse_attribute() {
                    Ok(attr) => attrs.push(attr),
                    Err(()) => self.sync(),
                }
                self.skip_newlines();
            }
            let is_struct = self.is("struct") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Name);
            if !attrs.is_empty() && !self.is("def") && !is_struct {
                let span = attrs[0].span;
                let _ = self.error_at::<()>("E0640", span, "an attribute must be followed by a `def` or a `struct`");
                attrs.clear();
            }
            let layout_attr = |attr: &Attr| matches!(attr.name.as_str(), "packed" | "align" | "size");
            for attr in &attrs {
                if layout_attr(attr) != is_struct {
                    let message = if is_struct { format!("`@{}` applies to functions, a struct takes `@packed`, `@align(N)` and `@size(N)`", attr.name) } else { format!("`@{}` applies to a struct, not a function", attr.name) };
                    let _ = self.error_at::<()>("E0640", attr.span, message);
                }
            }
            if self.is("def") {
                match self.parse_function() {
                    Ok(Some(mut function)) => {
                        function.attrs = attrs;
                        items.push(Item::Function(function));
                    }
                    Ok(None) => {}
                    Err(()) => self.sync(),
                }
            } else if self.is("struct") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Name) {
                match self.parse_struct() {
                    Ok(def) => {
                        let helpers = self.struct_helpers(&def, &attrs);
                        items.push(Item::Struct(def));
                        items.extend(helpers.into_iter().map(Item::Function));
                    }
                    Err(()) => self.sync(),
                }
            } else if self.is("enum") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Name) {
                match self.parse_enum() {
                    Ok(def) => items.push(Item::Enum(def)),
                    Err(()) => self.sync(),
                }
            } else if self.is("use") || self.is("using") || self.is("*") {
                match self.parse_import() {
                    Ok(import) => items.push(Item::Import(import)),
                    Err(()) => self.sync(),
                }
            } else {
                match self.parse_statement() {
                    Ok(stmt) => {
                        items.extend(self.pending.drain(..).map(Item::Stmt));
                        items.push(Item::Stmt(stmt));
                    }
                    Err(()) => self.sync(),
                }
            }
            items.extend(self.lifted.drain(..).map(Item::Function));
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
            if self.is("}") {
                break Closer::Brace;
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
                Ok(stmt) => {
                    stmts.append(&mut self.pending);
                    stmts.push(stmt);
                }
                Err(()) => self.sync(),
            }
        };
        let span = self.span_from(start);
        (Block { stmts, span }, closer)
    }

    fn missing_close<T>(&mut self, opener: Span, what: &str) -> PResult<T> {
        self.diags
            .error("E0103", opener, format!("{what} is missing its closing `}}`"))
            .mark_incomplete();
        Err(())
    }

    fn line_opens_block(&self) -> bool {
        let mut offset = 0;
        let mut last = None;
        while let Some(token) = self.peek_at(offset) {
            if token.kind == TokenKind::Newline {
                break;
            }
            last = Some(token);
            offset += 1;
        }
        matches!(last, Some(token) if token.kind == TokenKind::Symbol && self.text_of(token) == "{")
    }

    fn recover_block(&mut self, opens: bool) {
        self.skip_to_eol();
        if !opens {
            return;
        }
        if self.peek_kind() == Some(TokenKind::Newline) {
            self.pos += 1;
        }
        let (_, closer) = self.parse_block();
        if matches!(closer, Closer::Brace) {
            self.pos += 1;
            self.skip_to_eol();
        }
    }

    fn expect_intro(&mut self) -> PResult<()> {
        if self.accept("::").is_some() {
            return Ok(());
        }
        if self.peek_kind() == Some(TokenKind::Bad) {
            return Err(());
        }
        let colon = self.is(":");
        let span = self.here();
        let message = format!("expected `::` before the block body, found {}", self.describe_current());
        let diagnostic = self.diags.error("E0101", span, message);
        if colon {
            diagnostic.note("block headers are written `header :: {`; a single `:` no longer opens a block");
        }
        Err(())
    }

    fn expect_open_brace(&mut self, what: &str) -> PResult<()> {
        if !self.is("{") {
            let span = self.here();
            let message = format!("{what} needs a `{{ ... }}` body, found {}", self.describe_current());
            self.diags
                .error("E0113", span, message)
                .note("block bodies are braced; only an `if` without an `else` may use a single statement after `::`");
            return Err(());
        }
        self.bump();
        if !self.at_eol() {
            self.unexpected::<()>("end of line after `{`")?;
        }
        if self.peek_kind() == Some(TokenKind::Newline) {
            self.pos += 1;
        }
        Ok(())
    }

    fn parse_braced(
        &mut self,
        opener: Span,
        what: &str,
        opens: bool,
        intro: bool,
    ) -> PResult<(Block, Span)> {
        let ready = (!intro || self.expect_intro().is_ok()) && self.expect_open_brace(what).is_ok();
        if !ready {
            self.recover_block(opens);
            return Err(());
        }
        let (block, closer) = self.parse_block();
        match closer {
            Closer::Brace => {
                let close = self.bump().span;
                Ok((block, close))
            }
            Closer::Eof => self.missing_close(opener, what),
        }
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

    fn stray_closer<T>(&mut self) -> PResult<T> {
        let token = self.bump();
        let word = self.text_of(token).to_string();
        let opens = self.line_opens_block();
        let diagnostic = self.diags.error(
            "E0102",
            token.span,
            format!("`{word}` without an open block"),
        );
        match word.as_str() {
            "end" => {
                diagnostic.suggest(token.span, "}", "blocks are closed with `}`; `end` is no longer part of Fabric");
            }
            "else" => {
                diagnostic.note("`else` follows the closing brace of an `if` body on the same line: `} else :: {`");
            }
            _ => {}
        }
        self.recover_block(opens);
        Err(())
    }

    fn parse_statement(&mut self) -> PResult<Stmt> {
        let start = self.start();
        if self.is("end") || self.is("else") || self.is("}") {
            return self.stray_closer();
        }
        if self.is("emit") {
            let opener = self.bump().span;
            if self.peek_kind() != Some(TokenKind::Var) {
                return self.unexpected("an explicit $Sink capability after `emit`");
            }
            let target = self.parse_varref();
            if !self.is("{") {
                return self.unexpected("`{`");
            }
            let opens = self.line_opens_block();
            let (body, _) = self.parse_braced(opener, "`emit` block", opens, false)?;
            self.finish_line()?;
            return Ok(Stmt { span: self.span_from(start), kind: StmtKind::Emit { target, body } });
        }
        if self.is("borrow") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Var) {
            let opener = self.bump().span;
            let target = self.parse_varref();
            let exclusive = if self.is("exclusive") {
                self.bump();
                true
            } else if self.is("shared") {
                self.bump();
                false
            } else {
                false
            };
            if !self.is("{") {
                return self.unexpected("`{`, `shared` or `exclusive` after the borrowed variable");
            }
            let opens = self.line_opens_block();
            let (body, _) = self.parse_braced(opener, "`borrow` block", opens, false)?;
            self.finish_line()?;
            return Ok(Stmt { span: self.span_from(start), kind: StmtKind::Borrow { target, exclusive, body } });
        }
        if self.is("match") && !self.is_at(1, "(") && self.peek_at(1).is_some() {
            return self.parse_match(start);
        }
        if self.is("if") {
            let opener = self.bump().span;
            return self.parse_if(start, opener, false);
        }
        if self.is("for")
            && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Var)
            && self.is_at(2, "in")
        {
            return self.parse_for(start);
        }
        if self.is("while") {
            let opener = self.bump().span;
            let opens = self.line_opens_block();
            let (cond, ok) = self.parse_header_expr();
            if !ok {
                self.recover_block(opens);
                return Err(());
            }
            let (body, _) = self.parse_braced(opener, "`while` block", opens, true)?;
            self.finish_line()?;
            return Ok(Stmt {
                span: self.span_from(start),
                kind: StmtKind::While { cond, body },
            });
        }
        self.parse_line(start)
    }

    fn fresh_var(&mut self, target: &VarRef) -> VarRef {
        VarRef { id: self.node(), name: target.name.clone(), state: false, span: target.span }
    }

    fn named_var(&mut self, name: String, span: Span) -> VarRef {
        VarRef { id: self.node(), name, state: false, span }
    }

    fn var_expr(&mut self, target: &VarRef) -> Expr {
        let var = self.fresh_var(target);
        let span = var.span;
        self.mk(ExprKind::Var(var), span)
    }

    fn binary(&mut self, op: BinOp, lhs: Expr, rhs: Expr, span: Span) -> Expr {
        self.mk(ExprKind::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) }, span)
    }

    fn assign_stmt(&mut self, target: VarRef, value: Expr, span: Span) -> Stmt {
        let part = Part {
            span,
            kind: PartKind::Assign { target, ty: None, value, capability_binding: false },
            joiner: None,
        };
        Stmt { span, kind: StmtKind::Line(Line { lib: None, parts: vec![part] }) }
    }

    fn parse_for(&mut self, start: usize) -> PResult<Stmt> {
        let opener = self.bump().span;
        let var = self.parse_varref();
        self.bump();
        let opens = self.line_opens_block();
        let (from, ok) = self.parse_header_expr();
        if !ok {
            self.recover_block(opens);
            return Err(());
        }
        if !self.is("to") {
            let _ = self.unexpected::<()>("`to` after the start of the range");
            self.recover_block(opens);
            return Err(());
        }
        self.bump();
        let (stop, ok) = self.parse_header_expr();
        if !ok {
            self.recover_block(opens);
            return Err(());
        }
        let step = if self.is("step") {
            self.bump();
            let (step, ok) = self.parse_header_expr();
            if !ok {
                self.recover_block(opens);
                return Err(());
            }
            Some(step)
        } else {
            None
        };
        let (mut body, _) = self.parse_braced(opener, "`for` block", opens, true)?;
        self.finish_line()?;
        let span = self.span_from(start);
        let header = Span::new(self.file, start, opener.end as usize);
        let key = start;

        let literal_step = match step.as_ref().map(|expr| &expr.kind) {
            None => Some(1.0),
            Some(ExprKind::Number(n)) => Some(*n),
            Some(ExprKind::Unary { op: UnOp::Neg, operand }) => match operand.kind {
                ExprKind::Number(n) => Some(-n),
                _ => None,
            },
            _ => None,
        };
        if literal_step == Some(0.0) {
            let at = step.as_ref().map(|expr| expr.span).unwrap_or(header);
            return self.error_at("E0114", at, "a `for` loop step of zero would never finish");
        }

        let init_target = self.fresh_var(&var);
        let init = self.assign_stmt(init_target, from, header);
        self.pending.push(init);

        let stop_temp = self.named_var(format!("for_stop_{key}"), stop.span);
        let mut inline_stop = None;
        if matches!(stop.kind, ExprKind::Number(_)) && literal_step.is_some() {
            inline_stop = Some(stop);
        } else {
            let span = stop.span;
            let target = self.fresh_var(&stop_temp);
            let assign = self.assign_stmt(target, stop, span);
            self.pending.push(assign);
        }

        let (cond, advance) = match literal_step {
            Some(n) => {
                let op = if n > 0.0 { BinOp::Lt } else { BinOp::Gt };
                let lhs = self.var_expr(&var);
                let rhs = match inline_stop {
                    Some(literal) => literal,
                    None => self.var_expr(&stop_temp),
                };
                let cond = self.binary(op, lhs, rhs, header);
                let advance = match step {
                    Some(expr) => expr,
                    None => self.mk(ExprKind::Number(1.0), header),
                };
                (cond, advance)
            }
            None => {
                let step = step.expect("a non-literal step is always written");
                let step_span = step.span;
                let step_temp = self.named_var(format!("for_step_{key}"), step_span);
                let target = self.fresh_var(&step_temp);
                let assign = self.assign_stmt(target, step, step_span);
                self.pending.push(assign);

                let up = self.var_expr(&step_temp);
                let zero_up = self.mk(ExprKind::Number(0.0), header);
                let positive = self.binary(BinOp::Gt, up, zero_up, header);
                let low = self.var_expr(&var);
                let high = self.var_expr(&stop_temp);
                let below = self.binary(BinOp::Lt, low, high, header);
                let counting_up = self.binary(BinOp::And, positive, below, header);

                let down = self.var_expr(&step_temp);
                let zero_down = self.mk(ExprKind::Number(0.0), header);
                let negative = self.binary(BinOp::Lt, down, zero_down, header);
                let high_again = self.var_expr(&var);
                let low_again = self.var_expr(&stop_temp);
                let above = self.binary(BinOp::Gt, high_again, low_again, header);
                let counting_down = self.binary(BinOp::And, negative, above, header);

                let cond = self.binary(BinOp::Or, counting_up, counting_down, header);
                let advance = self.var_expr(&step_temp);
                (cond, advance)
            }
        };

        let target = self.fresh_var(&var);
        let increment = Part { span: header, kind: PartKind::Compound { target, op: BinOp::Add, value: advance }, joiner: None };
        body.stmts.push(Stmt { span: header, kind: StmtKind::Line(Line { lib: None, parts: vec![increment] }) });
        Ok(Stmt { span, kind: StmtKind::While { cond, body } })
    }

    fn parse_if(&mut self, start: usize, opener: Span, chained: bool) -> PResult<Stmt> {
        let opens = self.line_opens_block();
        let (cond, ok) = self.parse_header_expr();
        if !ok || self.expect_intro().is_err() {
            self.recover_block(opens);
            return Err(());
        }
        if !chained && !self.is("{") && !self.at_eol() {
            if self.is("if") || self.is("while") || self.is("emit") {
                let span = self.here();
                let _ = self.error_at::<()>(
                    "E0113",
                    span,
                    "a single-statement body must be a plain statement; use `{ ... }` for nested blocks",
                );
                self.recover_block(false);
                return Err(());
            }
            let body_start = self.start();
            let stmt = self.parse_line(body_start)?;
            let span = stmt.span;
            return Ok(Stmt {
                span: self.span_from(start),
                kind: StmtKind::If {
                    cond,
                    then_block: Block { stmts: vec![stmt], span },
                    else_block: None,
                },
            });
        }
        let (then_block, _) = self.parse_braced(opener, "`if` block", opens, false)?;
        let else_block = if self.is("else") {
            let else_span = self.bump().span;
            Some(self.parse_else(else_span)?)
        } else {
            self.finish_line()?;
            None
        };
        Ok(Stmt {
            span: self.span_from(start),
            kind: StmtKind::If {
                cond,
                then_block,
                else_block,
            },
        })
    }

    fn parse_else(&mut self, else_span: Span) -> PResult<Block> {
        if self.is("if") {
            let start = self.start();
            let opener = self.bump().span;
            let stmt = self.parse_if(start, opener, true)?;
            return Ok(Block {
                span: stmt.span,
                stmts: vec![stmt],
            });
        }
        let opens = self.line_opens_block();
        let (block, _) = self.parse_braced(else_span, "`else` block", opens, true)?;
        self.finish_line()?;
        Ok(block)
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
                // `>>` is deliberately reserved for binding I/O capabilities.
                // Ordinary typed values continue to use `=`; `==` is always equality.
                let capability_binding = if ty.ty.is_capability() {
                    self.expect(">>")?;
                    true
                } else {
                    self.expect("=")?;
                    false
                };
                let value = self.parse_expr(0)?;
                PartKind::Assign {
                    target,
                    ty: Some(ty),
                    value,
                    capability_binding,
                }
            } else if self.is(".") && !target.state && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Name) && self.field_assignment_ahead() {
                let mut path = Vec::new();
                while self.accept(".").is_some() {
                    path.push(self.parse_name("a field name")?);
                }
                if let Some(op) = self.peek_compound() {
                    self.bump();
                    let rhs = self.parse_expr(0)?;
                    let mut read = self.var_expr(&target);
                    for part in &path {
                        let span = part.span;
                        read = self.mk(ExprKind::Field { base: Box::new(read), name: part.clone() }, span);
                    }
                    let span = rhs.span;
                    let value = self.binary(op, read, rhs, span);
                    PartKind::SetField { target, path, value }
                } else {
                    self.expect("=")?;
                    let value = self.parse_expr(0)?;
                    PartKind::SetField { target, path, value }
                }
            } else if self.is("=") && !target.state {
                self.bump();
                let value = self.parse_expr(0)?;
                PartKind::Assign {
                    target,
                    ty: None,
                    value,
                    capability_binding: false,
                }
            } else if self.is(">>") && !target.state {
                let span = self.here();
                return self.error_at(
                    "E0101",
                    span,
                    "capability binding requires an explicit `$[io::Sink]` or `$[io::Stdout]` type annotation",
                );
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

    fn field_assignment_ahead(&self) -> bool {
        let mut offset = 0;
        while self.is_at(offset, ".") && self.peek_at(offset + 1).is_some_and(|next| next.kind == TokenKind::Name) {
            offset += 2;
        }
        matches!(self.peek_at(offset).map(|token| self.text_of(token)), Some("=" | "+=" | "-=" | "*=" | "/="))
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


    fn parse_field(&mut self, named_type_required: bool) -> PResult<FieldDef> {
        let start = self.start();
        if self.peek_kind() != Some(TokenKind::Var) {
            return self.unexpected("a `$field` name");
        }
        let token = self.bump();
        let text = self.text_of(token).to_string();
        let name = Ident { name: text[1..].to_string(), span: token.span };
        let mut ty = None;
        let mut storage = None;
        if self.peek_kind() == Some(TokenKind::Type) {
            let token = self.bump();
            let raw = self.text_of(token).to_string();
            let inner = &raw[2..raw.len() - 1];
            match Scalar::from_name(inner) {
                Some(scalar) => {
                    storage = Some(scalar);
                    ty = Some(TypeAnn { ty: Ty::Num, span: token.span });
                }
                None => {
                    let parsed = Ty::from_annotation(inner).unwrap_or(Ty::Any);
                    ty = Some(TypeAnn { ty: parsed, span: token.span });
                }
            }
        } else if named_type_required {
            return self.unexpected("a field type such as `$[number]` or `$[f32]`");
        }
        let default = if self.accept("=").is_some() { Some(self.parse_expr(0)?) } else { None };
        Ok(FieldDef { name, ty, storage, default, span: self.span_from(start) })
    }

    fn parse_struct(&mut self) -> PResult<StructDef> {
        let start = self.start();
        let opener = self.bump().span;
        let name = self.parse_name("a struct name")?;
        let opens = self.line_opens_block();
        if self.expect_intro().is_err() || self.expect_open_brace("a struct").is_err() {
            self.recover_block(opens);
            return Err(());
        }
        let mut fields: Vec<FieldDef> = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek().is_none() {
                return self.missing_close(opener, "struct");
            }
            if self.is("}") {
                self.bump();
                break;
            }
            let field = self.parse_field(true)?;
            if fields.iter().any(|earlier| earlier.name.name == field.name.name) {
                self.diags.error("E0207", field.name.span, format!("duplicate field `${}`", field.name.name));
            }
            fields.push(field);
            self.finish_line()?;
        }
        self.finish_line()?;
        Ok(StructDef { span: self.span_from(start), name, fields })
    }

    fn struct_helpers(&mut self, def: &StructDef, attrs: &[Attr]) -> Vec<FunctionDef> {
        let fields: Vec<crate::typedef::Field> = def
            .fields
            .iter()
            .map(|field| crate::typedef::Field {
                name: field.name.name.as_str().into(),
                ty: field.ty.map(|ann| ann.ty),
                default: None,
                storage: field.storage,
            })
            .collect();
        let number = |name: &str| attrs.iter().find(|attr| attr.name == name).map(|attr| (attr.span, attr.arg.as_deref().and_then(|text| text.parse::<usize>().ok())));
        let packed = attrs.iter().any(|attr| attr.name == "packed");
        let mut minimum = 1usize;
        if let Some((span, value)) = number("align") {
            match value.filter(|value| value.is_power_of_two()) {
                Some(value) => minimum = value,
                None => {
                    self.diags.error("E0643", span, "`@align` needs a power of two such as `@align(16)`");
                }
            }
        }
        let Some((offsets, size, align)) = crate::typedef::layout_of(&fields, packed, minimum) else {
            if !attrs.is_empty() {
                self.diags.error("E0643", def.span, format!("layout attributes need a struct whose fields are all scalar (`{}` is not)", def.name.name));
            }
            return Vec::new();
        };
        if let Some((span, value)) = number("size") {
            match value {
                Some(value) if value == size => {}
                Some(value) => {
                    self.diags.error("E0643", span, format!("`{}` is {size} bytes with this layout, not the {value} that `@size` requires", def.name.name));
                }
                None => {
                    self.diags.error("E0643", span, "`@size` needs a whole number such as `@size(16)`");
                }
            }
        }
        let owner = &def.name.name;
        let mut text = String::new();
        let block = "$block $[raw::Block], $base $[number]";
        text.push_str(&format!("def {owner}::sizeof() -> $[number] :: {{\n    return {size}\n}}\n"));
        text.push_str(&format!("def {owner}::alignof() -> $[number] :: {{\n    return {align}\n}}\n"));
        let mut loads = Vec::new();
        let mut stores = Vec::new();
        for (field, offset) in fields.iter().zip(&offsets) {
            let name = &field.name;
            text.push_str(&format!("def {owner}::offset_{name}() -> $[number] :: {{\n    return {offset}\n}}\n"));
            let at = format!("->offset:$base + {offset}");
            let (get, set, ty) = match (field.storage, field.ty) {
                (Some(scalar), _) => (
                    format!("raw::load(->block:$block, {at}, ->type:\"{}\")", scalar.name()),
                    format!("raw::store(->block:$block, {at}, ->type:\"{}\", ->value:$value)", scalar.name()),
                    "number".to_string(),
                ),
                (None, Some(Ty::Vec(kind))) => (
                    format!("simd::load_{}(->block:$block, {at})", kind.name()),
                    format!("simd::store(->block:$block, {at}, ->vector:$value)"),
                    kind.name().to_string(),
                ),
                _ => continue,
            };
            text.push_str(&format!("def {owner}::get_{name}({block}) -> $[{ty}] :: {{\n    return {get}\n}}\n"));
            text.push_str(&format!("def {owner}::set_{name}({block}, $value $[{ty}]) :: {{\n    {set}\n}}\n"));
            loads.push(format!("->{name}:{owner}::get_{name}($block, $base)"));
            stores.push(format!("{owner}::set_{name}($block, $base, $value.{name})"));
        }
        text.push_str(&format!("def {owner}::load({block}) -> $[{owner}] :: {{\n    return {owner}({})\n}}\n", loads.join(", ")));
        text.push_str(&format!("def {owner}::store({block}, $value $[{owner}]) :: {{\n"));
        for store in &stores {
            text.push_str(&format!("    {store}\n"));
        }
        text.push_str("}\n");

        let tokens: Vec<Token> = lex(self.file, &text).into_iter().filter(|token| !token.kind.is_trivia()).collect();
        let mut sub = Parser {
            source: &text,
            file: self.file,
            tokens,
            pos: 0,
            diags: &mut *self.diags,
            next_node: self.next_node,
            prev_end: 0,
            pending: Vec::new(),
            lifted: Vec::new(),
            lambdas: 0,
        };
        let items = sub.parse_items();
        self.next_node = sub.next_node;
        items
            .into_iter()
            .filter_map(|item| match item {
                Item::Function(mut function) => {
                    function.respan(def.span);
                    Some(function)
                }
                _ => None,
            })
            .collect()
    }

    fn parse_enum(&mut self) -> PResult<EnumDef> {
        let start = self.start();
        let opener = self.bump().span;
        let name = self.parse_name("an enum name")?;
        let opens = self.line_opens_block();
        if self.expect_intro().is_err() || self.expect_open_brace("an enum").is_err() {
            self.recover_block(opens);
            return Err(());
        }
        let mut variants: Vec<VariantDef> = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek().is_none() {
                return self.missing_close(opener, "enum");
            }
            if self.is("}") {
                self.bump();
                break;
            }
            let variant_start = self.start();
            let variant = self.parse_name("a variant name")?;
            let mut fields = Vec::new();
            if self.accept("(").is_some() {
                while self.accept(")").is_none() {
                    fields.push(self.parse_field(false)?);
                    if !self.is(")") {
                        self.expect(",")?;
                    }
                }
            }
            if variants.iter().any(|earlier| earlier.name.name == variant.name) {
                self.diags.error("E0207", variant.span, format!("duplicate variant `{}`", variant.name));
            }
            variants.push(VariantDef { span: self.span_from(variant_start), name: variant, fields });
            self.finish_line()?;
        }
        self.finish_line()?;
        Ok(EnumDef { span: self.span_from(start), name, variants })
    }

    fn parse_pattern(&mut self) -> PResult<Pattern> {
        let start = self.start();
        let id = self.node();
        let Some(token) = self.peek() else {
            return self.unexpected("a pattern");
        };
        let text = self.text_of(token).to_string();
        let kind = match token.kind {
            TokenKind::Var => {
                let var = self.parse_varref();
                if var.state {
                    return self.error_at("E0108", var.span, "a pattern variable must be a plain $variable");
                }
                PatKind::Bind(var)
            }
            TokenKind::Number | TokenKind::Str => PatKind::Literal(self.parse_unary()?),
            TokenKind::Symbol if text == "-" => PatKind::Literal(self.parse_unary()?),
            TokenKind::Name if matches!(text.as_str(), "true" | "false" | "nil") => PatKind::Literal(self.parse_unary()?),
            TokenKind::Name if text == "_" => {
                self.bump();
                PatKind::Wild
            }
            TokenKind::Name if !is_keyword(&text) => {
                let path = self.parse_path(false, false)?;
                let mut binds = Vec::new();
                if self.accept("(").is_some() {
                    loop {
                        self.skip_newlines();
                        if self.accept(")").is_some() {
                            break;
                        }
                        match self.peek() {
                            Some(token) if token.kind == TokenKind::Var => {
                                let var = self.parse_varref();
                                binds.push(Some(var));
                            }
                            Some(token) if token.kind == TokenKind::Name && self.text_of(token) == "_" => {
                                self.bump();
                                binds.push(None);
                            }
                            _ => return self.unexpected("a `$name` or `_` inside the pattern"),
                        }
                        if !self.is(")") {
                            self.expect(",")?;
                        }
                    }
                }
                PatKind::Variant { path, binds }
            }
            _ => return self.unexpected("a pattern"),
        };
        Ok(Pattern { id, span: self.span_from(start), kind })
    }

    fn parse_match(&mut self, start: usize) -> PResult<Stmt> {
        let opener = self.bump().span;
        let opens = self.line_opens_block();
        let (subject, ok) = self.parse_header_expr();
        if !ok {
            self.recover_block(opens);
            return Err(());
        }
        if self.expect_intro().is_err() || self.expect_open_brace("a `match` block").is_err() {
            self.recover_block(opens);
            return Err(());
        }
        let mut arms = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek().is_none() {
                return self.missing_close(opener, "`match` block");
            }
            if self.is("}") {
                self.bump();
                break;
            }
            let arm_start = self.start();
            let pattern = self.parse_pattern()?;
            self.expect_intro()?;
            let body = if self.is("{") {
                let arm_opener = self.here();
                self.expect_open_brace("a match arm")?;
                let (block, closer) = self.parse_block();
                match closer {
                    Closer::Brace => {
                        self.bump();
                    }
                    Closer::Eof => return self.missing_close(arm_opener, "match arm"),
                }
                self.finish_line()?;
                block
            } else {
                let stmt = self.parse_statement()?;
                let span = stmt.span;
                let mut stmts = std::mem::take(&mut self.pending);
                stmts.push(stmt);
                Block { stmts, span }
            };
            arms.push(MatchArm { span: self.span_from(arm_start), pattern, body });
        }
        self.finish_line()?;
        Ok(Stmt { span: self.span_from(start), kind: StmtKind::Match { subject, arms } })
    }

    fn collect_free(&self, block: &Block, params: &[String]) -> Vec<String> {
        let mut read: Vec<String> = Vec::new();
        let mut assigned: Vec<String> = Vec::new();
        fn note_expr(expr: &Expr, read: &mut Vec<String>) {
            let mut visit = |node: &Expr| match &node.kind {
                ExprKind::Var(var) | ExprKind::Move(var) => read.push(var.name.clone()),
                ExprKind::IncDec { target, .. } => read.push(target.name.clone()),
                ExprKind::Lambda { captures, .. } => read.extend(captures.iter().map(|var| var.name.clone())),
                _ => {}
            };
            walk_expr(expr, &mut visit);
        }
        walk_block(block, &mut |stmt| match &stmt.kind {
            StmtKind::Line(line) => {
                for part in &line.parts {
                    match &part.kind {
                        PartKind::Assign { target, .. } => assigned.push(target.name.clone()),
                        PartKind::Compound { target, .. } | PartKind::IncDec { target, .. } | PartKind::Borrow { target, .. } => read.push(target.name.clone()),
                        PartKind::SetField { target, .. } => read.push(target.name.clone()),
                        _ => {}
                    }
                    for expr in part_exprs(part) {
                        note_expr(expr, &mut read);
                    }
                }
            }
            StmtKind::If { cond, .. } | StmtKind::While { cond, .. } => note_expr(cond, &mut read),
            StmtKind::Emit { target, .. } | StmtKind::Borrow { target, .. } => read.push(target.name.clone()),
            StmtKind::Match { subject, arms } => {
                note_expr(subject, &mut read);
                for arm in arms {
                    match &arm.pattern.kind {
                        PatKind::Bind(var) => assigned.push(var.name.clone()),
                        PatKind::Variant { binds, .. } => assigned.extend(binds.iter().flatten().map(|var| var.name.clone())),
                        PatKind::Literal(expr) => note_expr(expr, &mut read),
                        PatKind::Wild => {}
                    }
                }
            }
        });
        let mut free: Vec<String> = Vec::new();
        for name in read {
            if !params.contains(&name) && !assigned.contains(&name) && !free.contains(&name) && name != "now" {
                free.push(name);
            }
        }
        free
    }

    fn parse_lambda(&mut self, start: usize) -> PResult<Expr> {
        let opener = self.here();
        let opens = self.line_opens_block();
        self.pos -= 0;
        let (_, params, ret) = self.parse_function_header(false)?;
        let (body, end) = self.parse_braced(opener, "function body", opens, true)?;
        let names: Vec<String> = params.iter().map(|param| param.name.name.clone()).collect();
        let free = self.collect_free(&body, &names);
        let span = self.span_from(start);
        self.lambdas += 1;
        let name = format!("<lambda#{}.{}>", self.file, self.lambdas);
        let mut all: Vec<Param> = free
            .iter()
            .map(|captured| Param { name: Ident { name: captured.clone(), span }, ty: None, default: None, owned: false, span })
            .collect();
        all.extend(params);
        let path = Path { segments: vec![Ident { name: name.clone(), span }], at: false, span };
        self.lifted.push(FunctionDef { attrs: Vec::new(), span, name: path, params: all, ret, body, end });
        let captures = free.iter().map(|captured| self.named_var(captured.clone(), span)).collect();
        Ok(self.mk(ExprKind::Lambda { name, captures }, span))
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

    fn adjacent(&self) -> bool {
        self.pos > 0 && self.tokens[self.pos - 1].span.end == self.tokens[self.pos].span.start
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

    fn joined_separator(&self) -> bool {
        let (Some(separator), Some(next)) = (self.peek(), self.peek_at(1)) else {
            return false;
        };
        self.pos > 0
            && self.tokens[self.pos - 1].span.end == separator.span.start
            && separator.span.end == next.span.start
    }

    fn parse_path(&mut self, allow_at: bool, stop_before_brace: bool) -> PResult<Path> {
        let start = self.start();
        let at = allow_at && self.accept("@").is_some();
        let mut segments = vec![self.parse_name("a name")?];
        while self.is("::") || self.is("--") || self.is(".") {
            if self.is("::")
                && ((stop_before_brace && self.is_at(1, "{")) || !self.joined_separator())
            {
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
        named: bool,
    ) -> PResult<(Path, Vec<Param>, Option<TypeAnn>)> {
        self.bump();
        let name = if named {
            self.parse_path(false, false)?
        } else {
            let span = self.here();
            Path { segments: Vec::new(), at: false, span }
        };
        self.expect("(")?;
        let mut params = Vec::new();
        while self.accept(")").is_none() {
            let param_start = self.start();
            let owned = self.is("move") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Var);
            if owned {
                self.bump();
            }
            if self.peek_kind() != Some(TokenKind::Var) {
                return self.unexpected("a `$parameter`");
            }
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
            let default = if self.accept("=").is_some() {
                Some(self.parse_expr(0)?)
            } else {
                None
            };
            params.push(Param {
                name: ident,
                ty,
                default,
                owned,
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
        Ok((name, params, ret))
    }

    fn parse_attribute(&mut self) -> PResult<Attr> {
        let start = self.start();
        self.bump();
        let name_token = self.bump();
        let name = self.text_of(name_token).to_string();
        if !ATTRIBUTES.contains(&name.as_str()) {
            let span = name_token.span;
            return self.error_at("E0640", span, format!("unknown attribute `@{name}`"));
        }
        let mut arg = None;
        if self.accept("(").is_some() {
            let Some(token) = self.peek().filter(|token| matches!(token.kind, TokenKind::Str | TokenKind::Number)) else {
                return self.unexpected("a string or whole-number argument");
            };
            self.bump();
            let raw = self.text_of(token).to_string();
            arg = if token.kind == TokenKind::Number {
                Some(raw.replace('_', ""))
            } else {
                match decode_string(&raw) {
                    Ok(decoded) => Some(decoded),
                    Err(message) => return self.error_at("E0003", token.span, message),
                }
            };
            if self.accept(")").is_none() {
                return self.unexpected("`)`");
            }
        }
        let span = self.span_from(start);
        self.finish_line()?;
        Ok(Attr { name, arg, span })
    }

    fn parse_function(&mut self) -> PResult<Option<FunctionDef>> {
        let start = self.start();
        let opener = self.here();
        let opens = self.line_opens_block();
        let Ok((name, params, ret)) = self.parse_function_header(true) else {
            self.recover_block(opens);
            return Ok(None);
        };
        let (body, end) = self.parse_braced(opener, "function body", opens, true)?;
        self.finish_line()?;
        Ok(Some(FunctionDef {
            attrs: Vec::new(),
            span: self.span_from(start),
            name,
            params,
            ret,
            body,
            end,
        }))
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

    fn parse_args(&mut self) -> PResult<Vec<Arg>> {
        let mut args: Vec<Arg> = Vec::new();
        loop {
            self.skip_newlines();
            if self.accept(")").is_some() {
                return Ok(args);
            }
            let arg = self.parse_arg()?;
            if arg.label.is_none() && args.iter().any(|earlier| earlier.label.is_some()) {
                self.diags
                    .error("E0111", arg.span, "positional argument after a labeled argument")
                    .note("write positional arguments first; labeled `->name:value` arguments come last");
                return Err(());
            }
            args.push(arg);
            self.skip_newlines();
            if !self.is(")") {
                self.expect(",")?;
            }
        }
    }

    fn parse_arg(&mut self) -> PResult<Arg> {
        let start = self.start();
        if self.accept("->").is_none() {
            let value = self.parse_expr(0)?;
            return Ok(Arg { label: None, span: self.span_from(start), value });
        }
        let label = match self.peek() {
            Some(token) if token.kind == TokenKind::Name && !is_keyword(self.text_of(token)) => {
                self.parse_name("an argument label")?
            }
            _ => {
                let span = self.here();
                let found = self.describe_current();
                self.diags
                    .error("E0112", span, format!("expected an argument label after `->`, found {found}"))
                    .note("a labeled argument is written `->name:value`");
                return Err(());
            }
        };
        if self.is("::") {
            let span = self.here();
            self.diags
                .error("E0112", span, format!("expected `:` after the label `->{}`, found `::`", label.name))
                .note("a labeled argument uses a single colon: `->name:value`");
            return Err(());
        }
        if !self.is(":") {
            let span = self.here();
            let found = self.describe_current();
            self.diags
                .error("E0112", span, format!("expected `:` after the label `->{}`, found {found}", label.name))
                .note("a labeled argument is written `->name:value`");
            return Err(());
        }
        self.bump();
        let value = self.parse_expr(0)?;
        Ok(Arg { label: Some(label), span: self.span_from(start), value })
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

        if self.is("move") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Var) {
            self.bump();
            let target = self.parse_varref();
            let span = self.span_from(start);
            return Ok(self.mk(ExprKind::Move(target), span));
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
                let parsed = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                    Some(digits) => match u64::from_str_radix(digits, 16) {
                        Ok(value) if value < (1u64 << 53) => Ok(value as f64),
                        _ => Ok(f64::INFINITY),
                    },
                    None => text.parse::<f64>(),
                };
                let value = match parsed {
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
                    let mut node = self.mk(ExprKind::Var(var), var_span);
                    loop {
                        if self.is(".") && self.peek_at(1).is_some_and(|next| next.kind == TokenKind::Name) && self.adjacent() {
                            self.bump();
                            let name = self.parse_name("a field name")?;
                            let span = self.span_from(start);
                            node = self.mk(ExprKind::Field { base: Box::new(node), name }, span);
                        } else if self.is("(") && self.adjacent() {
                            self.bump();
                            let args = self.parse_args()?;
                            let span = self.span_from(start);
                            node = self.mk(ExprKind::CallValue { callee: Box::new(node), args }, span);
                        } else {
                            break;
                        }
                    }
                    node
                }
            }
            TokenKind::Name if (text == "attempt" || text == "try") && !self.is_at(1, "(") && !self.is_at(1, "::") => {
                self.bump();
                let operand = self.parse_unary()?;
                let span = self.span_from(start);
                let kind = if text == "attempt" { ExprKind::Attempt(Box::new(operand)) } else { ExprKind::Try(Box::new(operand)) };
                self.mk(kind, span)
            }
            TokenKind::Name if text == "def" => {
                if self.is_at(1, "(") {
                    return self.parse_lambda(start);
                }
                self.bump();
                let path = self.parse_path(false, false)?;
                let span = self.span_from(start);
                self.mk(ExprKind::FuncRef(path), span)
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
                let args = self.parse_args()?;
                let span = self.span_from(start);
                self.mk(ExprKind::Call { callee, args }, span)
            }
            _ => {
                if token.kind == TokenKind::Symbol && text == "=" {
                    let span = token.span;
                    self.diags
                        .error("E0101", span, "`=` is an assignment operator and cannot appear inside an expression")
                        .note("use `==` for equality; `=` assigns ordinary values and `>>` binds I/O capabilities");
                    return Err(());
                }
                return self.unexpected("an expression");
            }
        };

        Ok(node)
    }
}


#[cfg(test)]
mod operator_tests {
    use super::*;

    fn parse(source: &str) -> Diagnostics {
        let mut diagnostics = Diagnostics::new();
        let _ = parse_module(0, "operator_test", source, &mut diagnostics);
        diagnostics
    }

    #[test]
    fn capability_binding_uses_double_right_angle() {
        let diagnostics = parse("$stdout $[io::Stdout] >> io::stdout()\n");
        assert!(!diagnostics.has_errors(), "{:#?}", diagnostics.items());
    }

    #[test]
    fn capability_binding_rejects_equals() {
        let diagnostics = parse("$stdout $[io::Stdout] = io::stdout()\n");
        assert!(diagnostics.has_errors());
    }

    #[test]
    fn capability_binding_requires_an_explicit_sink_type() {
        let diagnostics = parse("$stdout >> io::stdout()\n");
        assert!(diagnostics.has_errors());
    }

    #[test]
    fn ordinary_typed_assignment_uses_equals() {
        let diagnostics = parse("$message $[string] = \"hello\"\n");
        assert!(!diagnostics.has_errors(), "{:#?}", diagnostics.items());
    }

    #[test]
    fn ordinary_assignment_rejects_capability_operator() {
        let diagnostics = parse("$message $[string] >> \"hello\"\n");
        assert!(diagnostics.has_errors());
    }

    #[test]
    fn labeled_arguments_parse_across_lines() {
        let diagnostics = parse("$d $[ink::Window] >> ink::open(\n    ->title:\"t\",\n    ->width:1280,\n    ->resizable:true\n)\n");
        assert!(!diagnostics.has_errors(), "{:#?}", diagnostics.items());
    }

    #[test]
    fn positional_after_labeled_is_rejected() {
        let diagnostics = parse("f(->a:1, 2)\n");
        assert!(diagnostics.items().iter().any(|item| item.code == "E0111"));
    }

    #[test]
    fn malformed_labels_are_rejected() {
        for source in ["f(->)\n", "f(->a 1)\n", "f(->a::1)\n", "f(->1:2)\n", "f(->end:2)\n"] {
            let diagnostics = parse(source);
            assert!(diagnostics.has_errors(), "{source}");
        }
    }

    #[test]
    fn return_arrow_in_definitions_is_unaffected() {
        let diagnostics = parse("def f($a $[number] = 1) -> $[number] :: {\n    return $a\n}\n");
        assert!(!diagnostics.has_errors(), "{:#?}", diagnostics.items());
    }

    #[test]
    fn hexadecimal_literal_parses() {
        let mut diagnostics = Diagnostics::new();
        let expression = parse_expression_source(0, "0xFF", &mut diagnostics).unwrap();
        assert!(matches!(expression.kind, ExprKind::Number(value) if value == 255.0));
    }

    fn codes(source: &str) -> Vec<&'static str> {
        parse(source).items().iter().map(|item| item.code).collect()
    }

    #[test]
    fn braced_blocks_parse_with_else_chains() {
        let source = "if $a :: {\n    $b = 1\n} else if $c :: {\n    $b = 2\n} else :: {\n    $b = 3\n}\n";
        assert!(codes(source).is_empty());
    }

    #[test]
    fn guard_clause_takes_a_single_statement() {
        let source = "if $key == \"escape\" :: eng::stop()\n";
        assert!(codes(source).is_empty());
    }

    #[test]
    fn event_handler_from_the_design_notes_parses() {
        let source = "if $kind == \"key\" :: {\n    $key $[string] = eng::key(->window:$display)\n    if $key == \"escape\" :: eng::stop()\n}\n";
        assert!(codes(source).is_empty());
    }

    #[test]
    fn namespace_separator_needs_no_whitespace() {
        assert!(codes("if ready() :: run()\n").is_empty());
        assert!(codes("$a = eng::key(->window:$d)\n").is_empty());
        assert_eq!(codes("$a = eng :: key()\n"), vec!["E0104"]);
    }

    #[test]
    fn end_is_rejected() {
        assert_eq!(codes("if true :: {\n}\nend\n"), vec!["E0102"]);
    }

    #[test]
    fn single_colon_header_is_rejected() {
        assert_eq!(codes("while true:\n"), vec!["E0101"]);
    }

    #[test]
    fn else_requires_braces_on_the_if_body() {
        assert_eq!(codes("if true :: $a = 1 else :: {\n}\n"), vec!["E0102"]);
    }

    #[test]
    fn else_must_share_the_closing_brace_line() {
        assert!(codes("if true :: {\n}\nelse :: {\n}\n").contains(&"E0102"));
    }

    #[test]
    fn non_if_blocks_need_braces() {
        assert_eq!(codes("while true :: $a = 1\n"), vec!["E0113"]);
        assert_eq!(codes("def f() :: return 1\n"), vec!["E0113"]);
    }

    #[test]
    fn unclosed_block_is_incomplete_input() {
        let diagnostics = parse("if true :: {\n    $a = 1\n");
        assert!(diagnostics.is_incomplete_input());
    }

    #[test]
    fn emit_keeps_its_own_form() {
        assert!(codes("emit $out {\n    io::push(\"x\")\n}\n").is_empty());
    }

    #[test]
    fn equality_remains_an_expression_operator() {
        let mut diagnostics = Diagnostics::new();
        let expression = parse_expression_source(
            0,
            "$left == $right",
            &mut diagnostics,
        );
        assert!(expression.is_some(), "{:#?}", diagnostics.items());
        assert!(!diagnostics.has_errors(), "{:#?}", diagnostics.items());
    }
}
