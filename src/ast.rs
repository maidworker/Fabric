// custom compiler - trademarked by wudk

use std::fmt::{self, Write as _};

use crate::span::{FileId, NodeId, SourceMap, Span};
use crate::types::{BinOp, Ty};

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub segments: Vec<Ident>,
    pub at: bool,
    pub span: Span,
}

impl Path {
    pub fn joined(&self) -> String {
        let body = self
            .segments
            .iter()
            .map(|segment| segment.name.as_str())
            .collect::<Vec<_>>()
            .join("::");
        if self.at { format!("@{body}") } else { body }
    }

    pub fn single(&self) -> Option<&str> {
        match (self.segments.as_slice(), self.at) {
            ([only], false) => Some(only.name.as_str()),
            _ => None,
        }
    }

    pub fn last(&self) -> &str {
        self.segments
            .last()
            .map(|segment| segment.name.as_str())
            .unwrap_or("")
    }
}

#[derive(Clone, Debug)]
pub struct Program {
    pub modules: Vec<Module>,
}

#[derive(Clone, Debug)]
pub struct Module {
    pub file: FileId,
    pub name: String,
    pub items: Vec<Item>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Item {
    Import(Import),
    Function(FunctionDef),
    Stmt(Stmt),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStyle {
    Legacy,
    Use,
    Using,
}

#[derive(Clone, Debug)]
pub struct ImportItem {
    pub path: Path,
    pub alias: Option<Ident>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ImportDecl {
    Namespace(Path),
    Alias { alias: Ident, target: Path },
    Items {
        items: Vec<ImportItem>,
        from: Option<Path>,
    },
}

#[derive(Clone, Debug)]
pub struct Import {
    pub span: Span,
    pub style: ImportStyle,
    pub decl: ImportDecl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeAnn {
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: Ident,
    pub ty: Option<TypeAnn>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FunctionDef {
    pub span: Span,
    pub name: Path,
    pub params: Vec<Param>,
    pub ret: Option<TypeAnn>,
    pub body: Block,
    pub end: Span,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Line(Line),
    If {
        cond: Expr,
        then_block: Block,
        else_block: Option<Block>,
    },
    While {
        cond: Expr,
        body: Block,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibKind {
    Task,
    Sync,
    Sched,
    Drop,
}

impl LibKind {
    pub fn name(self) -> &'static str {
        match self {
            LibKind::Task => "task",
            LibKind::Sync => "sync",
            LibKind::Sched => "sched",
            LibKind::Drop => "drop",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lib {
    pub kind: LibKind,
    pub legacy: bool,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joiner {
    Chain,
    Compose,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub lib: Option<Lib>,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub span: Span,
    pub kind: PartKind,
    pub joiner: Option<Joiner>,
}

#[derive(Clone, Debug)]
pub enum PartKind {
    Assign {
        target: VarRef,
        ty: Option<TypeAnn>,
        value: Expr,
    },
    Compound {
        target: VarRef,
        op: BinOp,
        value: Expr,
    },
    IncDec {
        target: VarRef,
        delta: i8,
    },
    Out {
        operands: Vec<Expr>,
    },
    Return {
        value: Option<Expr>,
    },
    Borrow {
        target: VarRef,
        acquire: bool,
    },
    Expr(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct VarRef {
    pub id: NodeId,
    pub name: String,
    pub state: bool,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub id: NodeId,
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Number(f64),
    Str(String),
    Bool(bool),
    Nil,
    Var(VarRef),
    Unary {
        op: UnOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        callee: Path,
        args: Vec<Expr>,
    },
    IncDec {
        target: VarRef,
        delta: i8,
        prefix: bool,
    },
    Group(Box<Expr>),
    Error,
}

impl Expr {
    pub fn is_call(&self) -> bool {
        matches!(self.kind, ExprKind::Call { .. })
    }

    pub fn peel(&self) -> &Expr {
        match &self.kind {
            ExprKind::Group(inner) => inner.peel(),
            _ => self,
        }
    }
}

fn fmt_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

impl fmt::Display for VarRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${}", self.name)?;
        if self.state {
            f.write_str(".State")?;
        }
        Ok(())
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExprKind::Number(value) => f.write_str(&fmt_number(*value)),
            ExprKind::Str(text) => write!(f, "{text:?}"),
            ExprKind::Bool(value) => write!(f, "{value}"),
            ExprKind::Nil => f.write_str("nil"),
            ExprKind::Var(var) => write!(f, "{var}"),
            ExprKind::Unary { op, operand } => match op {
                UnOp::Neg => write!(f, "-{operand}"),
                UnOp::Not => write!(f, "not {operand}"),
            },
            ExprKind::Binary { op, lhs, rhs } => write!(f, "{lhs} {op} {rhs}"),
            ExprKind::Call { callee, args } => {
                write!(f, "{}(", callee.joined())?;
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                f.write_str(")")
            }
            ExprKind::IncDec {
                target,
                delta,
                prefix,
            } => {
                let sign = if *delta > 0 { "++" } else { "--" };
                if *prefix {
                    write!(f, "{sign}{target}")
                } else {
                    write!(f, "{target}{sign}")
                }
            }
            ExprKind::Group(inner) => write!(f, "({inner})"),
            ExprKind::Error => f.write_str("<error>"),
        }
    }
}

impl Program {
    pub fn functions(&self) -> impl Iterator<Item = &FunctionDef> {
        self.modules.iter().flat_map(|module| {
            module.items.iter().filter_map(|item| match item {
                Item::Function(function) => Some(function),
                _ => None,
            })
        })
    }
}

pub fn walk_expr<'a>(expr: &'a Expr, visit: &mut impl FnMut(&'a Expr)) {
    visit(expr);
    match &expr.kind {
        ExprKind::Unary { operand, .. } => walk_expr(operand, visit),
        ExprKind::Binary { lhs, rhs, .. } => {
            walk_expr(lhs, visit);
            walk_expr(rhs, visit);
        }
        ExprKind::Call { args, .. } => args.iter().for_each(|arg| walk_expr(arg, visit)),
        ExprKind::Group(inner) => walk_expr(inner, visit),
        _ => {}
    }
}

pub fn part_exprs(part: &Part) -> Vec<&Expr> {
    match &part.kind {
        PartKind::Assign { value, .. } | PartKind::Compound { value, .. } => vec![value],
        PartKind::Out { operands } => operands.iter().collect(),
        PartKind::Return { value } => value.iter().collect(),
        PartKind::Expr(expr) => vec![expr],
        PartKind::IncDec { .. } | PartKind::Borrow { .. } => Vec::new(),
    }
}

pub fn walk_block<'a>(block: &'a Block, visit: &mut impl FnMut(&'a Stmt)) {
    for stmt in &block.stmts {
        visit(stmt);
        match &stmt.kind {
            StmtKind::If {
                then_block,
                else_block,
                ..
            } => {
                walk_block(then_block, visit);
                if let Some(other) = else_block {
                    walk_block(other, visit);
                }
            }
            StmtKind::While { body, .. } => walk_block(body, visit),
            StmtKind::Line(_) => {}
        }
    }
}

struct Dumper<'a> {
    map: &'a SourceMap,
    out: String,
}

impl Dumper<'_> {
    fn at(&self, span: Span) -> String {
        let start = self.map.locate(span);
        let end = self.map.locate_end(span);
        format!("{}:{}-{}:{}", start.line, start.column, end.line, end.column)
    }

    fn line(&mut self, depth: usize, text: &str, span: Span) {
        let at = self.at(span);
        let _ = writeln!(self.out, "{}{}  [{}]", "  ".repeat(depth), text, at);
    }

    fn path(&self, path: &Path) -> String {
        path.joined()
    }

    fn import(&mut self, depth: usize, import: &Import) {
        let style = match import.style {
            ImportStyle::Legacy => "put",
            ImportStyle::Use => "use",
            ImportStyle::Using => "using",
        };
        self.line(depth, &format!("Import {style}"), import.span);
        match &import.decl {
            ImportDecl::Namespace(path) => {
                let text = format!("Namespace {}", self.path(path));
                self.line(depth + 1, &text, path.span);
            }
            ImportDecl::Alias { alias, target } => {
                let text = format!("Alias {} = {}", alias.name, self.path(target));
                self.line(depth + 1, &text, alias.span.to(target.span));
            }
            ImportDecl::Items { items, from } => {
                if let Some(from) = from {
                    let text = format!("From {}", self.path(from));
                    self.line(depth + 1, &text, from.span);
                }
                for item in items {
                    let mut text = format!("Item {}", self.path(&item.path));
                    if let Some(alias) = &item.alias {
                        text.push_str(&format!(" as {}", alias.name));
                    }
                    self.line(depth + 1, &text, item.span);
                }
            }
        }
    }

    fn function(&mut self, depth: usize, function: &FunctionDef) {
        let params = function
            .params
            .iter()
            .map(|param| match &param.ty {
                Some(ty) => format!("${} $[{}]", param.name.name, ty.ty),
                None => format!("${}", param.name.name),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let ret = function
            .ret
            .map(|ty| format!(" -> $[{}]", ty.ty))
            .unwrap_or_default();
        let text = format!("Function {}({}){}", self.path(&function.name), params, ret);
        self.line(depth, &text, function.span);
        self.block(depth + 1, &function.body);
    }

    fn block(&mut self, depth: usize, block: &Block) {
        for stmt in &block.stmts {
            self.stmt(depth, stmt);
        }
    }

    fn stmt(&mut self, depth: usize, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::If {
                cond,
                then_block,
                else_block,
            } => {
                self.line(depth, "If", stmt.span);
                self.line(depth + 1, "Condition", cond.span);
                self.expr(depth + 2, cond);
                self.line(depth + 1, "Then", then_block.span);
                self.block(depth + 2, then_block);
                if let Some(other) = else_block {
                    self.line(depth + 1, "Else", other.span);
                    self.block(depth + 2, other);
                }
            }
            StmtKind::While { cond, body } => {
                self.line(depth, "While", stmt.span);
                self.line(depth + 1, "Condition", cond.span);
                self.expr(depth + 2, cond);
                self.line(depth + 1, "Body", body.span);
                self.block(depth + 2, body);
            }
            StmtKind::Line(line) => {
                let head = match line.lib {
                    Some(lib) => format!("Line %{}", lib.kind.name()),
                    None => "Line".to_string(),
                };
                self.line(depth, &head, stmt.span);
                for part in &line.parts {
                    self.part(depth + 1, part);
                }
            }
        }
    }

    fn part(&mut self, depth: usize, part: &Part) {
        let joiner = match part.joiner {
            Some(Joiner::Chain) => " ::",
            Some(Joiner::Compose) => " ++",
            None => "",
        };
        match &part.kind {
            PartKind::Assign { target, ty, value } => {
                let kind = ty.map(|t| format!(" $[{}]", t.ty)).unwrap_or_default();
                self.line(depth, &format!("Assign {target}{kind}{joiner}"), part.span);
                self.expr(depth + 1, value);
            }
            PartKind::Compound { target, op, value } => {
                self.line(depth, &format!("Compound {target} {op}={joiner}"), part.span);
                self.expr(depth + 1, value);
            }
            PartKind::IncDec { target, delta } => {
                let sign = if *delta > 0 { "++" } else { "--" };
                self.line(depth, &format!("IncDec {target}{sign}{joiner}"), part.span);
            }
            PartKind::Out { operands } => {
                self.line(depth, &format!("Out{joiner}"), part.span);
                for operand in operands {
                    self.expr(depth + 1, operand);
                }
            }
            PartKind::Return { value } => {
                self.line(depth, &format!("Return{joiner}"), part.span);
                if let Some(value) = value {
                    self.expr(depth + 1, value);
                }
            }
            PartKind::Borrow { target, acquire } => {
                let word = if *acquire { "acquire" } else { "release" };
                self.line(depth, &format!("Borrow {word} {target}{joiner}"), part.span);
            }
            PartKind::Expr(expr) => {
                self.line(depth, &format!("Expr{joiner}"), part.span);
                self.expr(depth + 1, expr);
            }
        }
    }

    fn expr(&mut self, depth: usize, expr: &Expr) {
        match &expr.kind {
            ExprKind::Number(value) => self.line(depth, &format!("Number {}", fmt_number(*value)), expr.span),
            ExprKind::Str(text) => self.line(depth, &format!("Str {text:?}"), expr.span),
            ExprKind::Bool(value) => self.line(depth, &format!("Bool {value}"), expr.span),
            ExprKind::Nil => self.line(depth, "Nil", expr.span),
            ExprKind::Var(var) => self.line(depth, &format!("Var {var}"), expr.span),
            ExprKind::Unary { op, operand } => {
                let name = match op {
                    UnOp::Neg => "Neg",
                    UnOp::Not => "Not",
                };
                self.line(depth, name, expr.span);
                self.expr(depth + 1, operand);
            }
            ExprKind::Binary { op, lhs, rhs } => {
                self.line(depth, &format!("Binary {op}"), expr.span);
                self.expr(depth + 1, lhs);
                self.expr(depth + 1, rhs);
            }
            ExprKind::Call { callee, args } => {
                self.line(depth, &format!("Call {}", self.path(callee)), expr.span);
                for arg in args {
                    self.expr(depth + 1, arg);
                }
            }
            ExprKind::IncDec {
                target,
                delta,
                prefix,
            } => {
                let sign = if *delta > 0 { "++" } else { "--" };
                let shown = if *prefix {
                    format!("prefix {sign}{target}")
                } else {
                    format!("postfix {target}{sign}")
                };
                self.line(depth, &format!("IncDec {shown}"), expr.span);
            }
            ExprKind::Group(inner) => {
                self.line(depth, "Group", expr.span);
                self.expr(depth + 1, inner);
            }
            ExprKind::Error => self.line(depth, "Error", expr.span),
        }
    }
}

pub fn dump_module(map: &SourceMap, module: &Module) -> String {
    let mut dumper = Dumper {
        map,
        out: String::new(),
    };
    dumper.line(0, &format!("Module {}", module.name), module.span);
    for item in &module.items {
        match item {
            Item::Import(import) => dumper.import(1, import),
            Item::Function(function) => dumper.function(1, function),
            Item::Stmt(stmt) => dumper.stmt(1, stmt),
        }
    }
    dumper.out
}

pub fn dump_program(map: &SourceMap, program: &Program) -> String {
    program
        .modules
        .iter()
        .map(|module| dump_module(map, module))
        .collect::<Vec<_>>()
        .join("")
}
