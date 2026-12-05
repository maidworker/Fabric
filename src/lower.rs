// custom compiler - trademarked by wudk

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::ast::*;
use crate::bytecode::{Function, Keep, Name, Op, Param as BcParam, Program};
use crate::sema::{Analysis, CallTarget};
use crate::span::Span;
use crate::types::{BinOp, Scope};
use crate::value::Value;

struct Lowerer<'a> {
    analysis: &'a Analysis,
    code: Vec<Op>,
    spans: Vec<Span>,
}

pub fn lower(modules: &[Module], analysis: &Analysis) -> Program {
    let mut functions: BTreeMap<Name, Rc<Function>> = BTreeMap::new();
    let mut main = Lowerer::new(analysis);
    let mut last_span = Span::default();

    for module in modules {
        last_span = Span::new(module.file, module.span.end as usize, module.span.end as usize);
        for item in &module.items {
            match item {
                Item::Stmt(stmt) => main.stmt(stmt),
                Item::Function(def) => {
                    let name = def.name.joined();
                    if let Some(info) = analysis.functions.get(&name) {
                        let mut body = Lowerer::new(analysis);
                        body.block(&def.body);
                        body.emit(Op::Const(Value::Nil), def.end);
                        body.emit(Op::Return, def.end);
                        let key: Name = name.as_str().into();
                        functions.insert(
                            key.clone(),
                            Rc::new(Function {
                                name: key,
                                params: def
                                    .params
                                    .iter()
                                    .map(|param| BcParam {
                                        name: param.name.name.as_str().into(),
                                        ty: param.ty.map(|t| t.ty),
                                    })
                                    .collect(),
                                ret: def.ret.map(|t| t.ty),
                                yields: info.yields,
                                code: body.code,
                                spans: body.spans,
                            }),
                        );
                    }
                }
                Item::Import(_) => {}
            }
        }
    }

    main.emit(Op::Const(Value::Nil), last_span);
    main.emit(Op::Return, last_span);

    Program {
        main: Rc::new(Function {
            name: "<main>".into(),
            params: Vec::new(),
            ret: None,
            yields: false,
            code: main.code,
            spans: main.spans,
        }),
        functions,
    }
}

impl<'a> Lowerer<'a> {
    fn new(analysis: &'a Analysis) -> Self {
        Self {
            analysis,
            code: Vec::new(),
            spans: Vec::new(),
        }
    }

    fn emit(&mut self, op: Op, span: Span) -> usize {
        self.code.push(op);
        self.spans.push(span);
        self.code.len() - 1
    }

    fn patch(&mut self, at: usize) {
        let here = self.code.len();
        if let Op::Jump(target) | Op::JumpFalse(target) | Op::SkipFalse(target) = &mut self.code[at] {
            *target = here;
        }
    }

    fn scope(&self, var: &VarRef) -> Scope {
        self.analysis
            .scopes
            .get(&var.id)
            .copied()
            .unwrap_or(Scope::Global)
    }

    fn block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Line(line) => self.line(line),
            StmtKind::If {
                cond,
                then_block,
                else_block,
            } => {
                self.expr(cond);
                let skip = self.emit(Op::JumpFalse(0), cond.span);
                self.block(then_block);
                match else_block {
                    Some(other) => {
                        let end = self.emit(Op::Jump(0), stmt.span);
                        self.patch(skip);
                        self.block(other);
                        self.patch(end);
                    }
                    None => self.patch(skip),
                }
            }
            StmtKind::While { cond, body } => {
                let start = self.code.len();
                self.expr(cond);
                let skip = self.emit(Op::JumpFalse(0), cond.span);
                self.block(body);
                self.emit(Op::Jump(start), stmt.span);
                self.patch(skip);
            }
        }
    }

    fn line(&mut self, line: &Line) {
        let lib = line.lib.map(|l| l.kind);
        let mut skips = Vec::new();
        for part in &line.parts {
            let check = self.part(part, lib);
            let more = part.joiner.is_some();
            match check {
                Some(true) => skips.push(self.emit(Op::JumpFalse(0), part.span)),
                Some(false) if more => skips.push(self.emit(Op::SkipFalse(0), part.span)),
                Some(false) => {
                    self.emit(Op::Pop, part.span);
                }
                None => {}
            }
        }
        for skip in skips {
            self.patch(skip);
        }
    }

    fn part(&mut self, part: &Part, lib: Option<LibKind>) -> Option<bool> {
        let span = part.span;
        match &part.kind {
            PartKind::Assign { target, ty, value } => {
                self.expr(value);
                let scope = self.scope(target);
                self.emit(
                    Op::Store(scope, target.name.as_str().into(), ty.map(|t| t.ty)),
                    span,
                );
                None
            }
            PartKind::Compound { target, op, value } => {
                self.expr(value);
                let scope = self.scope(target);
                self.emit(Op::Compound(scope, target.name.as_str().into(), *op), span);
                None
            }
            PartKind::IncDec { target, delta } => {
                let scope = self.scope(target);
                self.emit(
                    Op::IncDec(scope, target.name.as_str().into(), *delta, Keep::Nothing),
                    span,
                );
                None
            }
            PartKind::Out { operands } => {
                for operand in operands {
                    self.expr(operand);
                }
                self.emit(Op::Out(operands.len()), span);
                None
            }
            PartKind::Return { value } => {
                match value {
                    Some(value) => self.expr(value),
                    None => {
                        self.emit(Op::Const(Value::Nil), span);
                    }
                }
                self.emit(Op::Return, span);
                None
            }
            PartKind::Borrow { target, acquire } => {
                let scope = self.scope(target);
                self.emit(Op::Borrow(scope, target.name.as_str().into(), *acquire), span);
                None
            }
            PartKind::Expr(expr) => match &expr.kind {
                ExprKind::Call { args, .. } => self.call_statement(expr, args, lib),
                _ => {
                    self.expr(expr);
                    Some(true)
                }
            },
        }
    }

    fn call_statement(&mut self, expr: &Expr, args: &[Expr], lib: Option<LibKind>) -> Option<bool> {
        let target = self.analysis.calls.get(&expr.id).cloned();
        match target {
            Some(CallTarget::Yield) => {
                if let Some(delay) = args.first() {
                    self.expr(delay);
                }
                self.emit(Op::Yield, expr.span);
                None
            }
            Some(CallTarget::Dispatch) => {
                let limited = args.first().is_some();
                if let Some(limit) = args.first() {
                    self.expr(limit);
                }
                self.emit(Op::Dispatch(limited), expr.span);
                None
            }
            Some(CallTarget::Release) => {
                if let Some(Expr {
                    kind: ExprKind::Var(var),
                    ..
                }) = args.first()
                {
                    let scope = self.scope(var);
                    self.emit(Op::Release(scope, var.name.as_str().into()), expr.span);
                }
                None
            }
            Some(CallTarget::User(name)) if lib == Some(LibKind::Task) => {
                for arg in args {
                    self.expr(arg);
                }
                self.emit(Op::Spawn(name.as_str().into(), args.len()), expr.span);
                None
            }
            _ => {
                self.expr(expr);
                Some(false)
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Number(n) => {
                self.emit(Op::Const(Value::Num(*n)), span);
            }
            ExprKind::Str(text) => {
                self.emit(Op::Const(Value::Text(text.as_str().into())), span);
            }
            ExprKind::Bool(b) => {
                self.emit(Op::Const(Value::Bool(*b)), span);
            }
            ExprKind::Nil | ExprKind::Error => {
                self.emit(Op::Const(Value::Nil), span);
            }
            ExprKind::Var(var) => {
                let scope = self.scope(var);
                let op = if var.state {
                    Op::State(scope, var.name.as_str().into())
                } else if var.name == "now" {
                    Op::LoadNow
                } else {
                    Op::Load(scope, var.name.as_str().into())
                };
                self.emit(op, span);
            }
            ExprKind::Group(inner) => self.expr(inner),
            ExprKind::Unary { op, operand } => {
                self.expr(operand);
                self.emit(
                    match op {
                        UnOp::Neg => Op::Neg,
                        UnOp::Not => Op::Not,
                    },
                    span,
                );
            }
            ExprKind::Binary { op, lhs, rhs } if op.is_logical() => {
                self.expr(lhs);
                let otherwise = self.emit(Op::JumpFalse(0), span);
                if *op == BinOp::And {
                    self.expr(rhs);
                    self.emit(Op::AssertBool, span);
                    let end = self.emit(Op::Jump(0), span);
                    self.patch(otherwise);
                    self.emit(Op::Const(Value::Bool(false)), span);
                    self.patch(end);
                } else {
                    self.emit(Op::Const(Value::Bool(true)), span);
                    let end = self.emit(Op::Jump(0), span);
                    self.patch(otherwise);
                    self.expr(rhs);
                    self.emit(Op::AssertBool, span);
                    self.patch(end);
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                self.expr(lhs);
                self.expr(rhs);
                self.emit(Op::Binary(*op), span);
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    self.expr(arg);
                }
                match self.analysis.calls.get(&expr.id) {
                    Some(CallTarget::User(name)) => {
                        self.emit(Op::Call(name.as_str().into(), args.len()), span);
                    }
                    Some(CallTarget::Native(native)) => {
                        self.emit(Op::CallNative(*native, args.len()), span);
                    }
                    _ => {
                        for _ in args {
                            self.emit(Op::Pop, span);
                        }
                        self.emit(Op::Const(Value::Nil), span);
                    }
                }
            }
            ExprKind::IncDec {
                target,
                delta,
                prefix,
            } => {
                let scope = self.scope(target);
                self.emit(
                    Op::IncDec(
                        scope,
                        target.name.as_str().into(),
                        *delta,
                        if *prefix { Keep::New } else { Keep::Old },
                    ),
                    span,
                );
            }
        }
    }
}
