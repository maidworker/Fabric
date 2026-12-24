use std::collections::BTreeMap;
use std::fmt::Write;

use crate::ast::{Block, Expr, ExprKind, FunctionDef, Item, PartKind, Program as AstProgram, Stmt, StmtKind, UnOp};
use crate::sema::Analysis;
use crate::types::{BinOp, Scope, Ty};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CType { F64, Bool, Str, Ptr, Void }

impl CType {
    fn of(ty: Ty) -> Self {
        match ty { Ty::Str => Self::Str, Ty::Bool => Self::Bool, Ty::Nil | Ty::Sink => Self::Ptr, _ => Self::F64 }
    }
    fn c(self) -> &'static str {
        match self { Self::F64 => "double", Self::Bool => "bool", Self::Str => "const char *", Self::Ptr => "void *", Self::Void => "void" }
    }
}

struct Emitter<'a> {
    analysis: &'a Analysis,
    out: String,
    indent: usize,
    emit_sink: Option<String>,
}

impl<'a> Emitter<'a> {
    fn line(&mut self, value: &str) { let _ = writeln!(self.out, "{}{}", "    ".repeat(self.indent), value); }
    fn symbol(name: &str) -> String {
        let mut result = String::from("f_");
        for ch in name.chars() { result.push(if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' }); }
        result
    }
    fn var_symbol(prefix: &str, name: &str) -> String {
        let symbol = Self::symbol(name);
        format!("{prefix}{}", &symbol[2..])
    }
    fn cstr(value: &str) -> String {
        let mut out = String::from("\"");
        for byte in value.bytes() {
            match byte {
                b'\\' => out.push_str("\\\\"), b'\"' => out.push_str("\\\""), b'\n' => out.push_str("\\n"),
                b'\r' => out.push_str("\\r"), b'\t' => out.push_str("\\t"),
                0x20..=0x7e => out.push(byte as char), _ => { let _ = write!(out, "\\{:03o}", byte); }
            }
        }
        out.push('\"'); out
    }
    fn variable(&self, var: &crate::ast::VarRef) -> String {
        let scope = self.analysis.scopes.get(&var.id).copied().unwrap_or(Scope::Local);
        let prefix = if scope == Scope::Global { "g_" } else { "v_" };
        Self::var_symbol(prefix, &var.name)
    }
    fn expr(&self, expr: &Expr) -> Result<String, String> {
        Ok(match &expr.kind {
            ExprKind::Number(n) => format!("({:.17})", n),
            ExprKind::Str(s) => Self::cstr(s),
            ExprKind::Bool(b) => if *b { "true".into() } else { "false".into() },
            ExprKind::Nil => "((void *)0)".into(),
            ExprKind::Var(v) => self.variable(v),
            ExprKind::Unary { op, operand } => {
                let value = self.expr(operand)?;
                match op { UnOp::Neg => format!("(-{value})"), UnOp::Not => format!("(!{value})") }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let a = self.expr(lhs)?; let b = self.expr(rhs)?;
                if *op == BinOp::Add && (self.ty_for_expr(lhs) == CType::Str || self.ty_for_expr(rhs) == CType::Str) {
                    return Err("native backend does not yet lower string concatenation".into());
                }
                match op {
                    BinOp::Pow => format!("pow({a}, {b})"),
                    BinOp::FloorDiv => format!("floor(({a}) / ({b}))"),
                    BinOp::Mod => format!("fmod(({a}), ({b}))"),
                    BinOp::Coalesce => format!("(({a}) != 0 ? ({a}) : ({b}))"),
                    BinOp::Eq if self.ty_for_expr(lhs) == CType::Str && self.ty_for_expr(rhs) == CType::Str => format!("(strcmp(({a}), ({b})) == 0)"),
                    BinOp::Ne if self.ty_for_expr(lhs) == CType::Str && self.ty_for_expr(rhs) == CType::Str => format!("(strcmp(({a}), ({b})) != 0)"),
                    BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge if self.ty_for_expr(lhs) == CType::Str && self.ty_for_expr(rhs) == CType::Str => {
                        let cmp = match op { BinOp::Lt => "< 0", BinOp::Gt => "> 0", BinOp::Le => "<= 0", _ => ">= 0" };
                        format!("(strcmp(({a}), ({b})) {cmp})")
                    }
                    BinOp::Eq => format!("(({a}) == ({b}))"), BinOp::Ne => format!("(({a}) != ({b}))"),
                    BinOp::And => format!("(({a}) && ({b}))"), BinOp::Or => format!("(({a}) || ({b}))"),
                    _ => format!("(({a}) {} ({b}))", op.symbol()),
                }
            }
            ExprKind::Call { callee, args } => {
                let args = args.iter().map(|arg| self.expr(arg)).collect::<Result<Vec<_>, _>>()?.join(", ");
                if callee.joined() == "io::stdout" {
                    "stdout".to_string()
                } else if callee.joined() == "io::push" {
                    format!("fwrite({args}, 1, strlen({args}), stdout)")
                } else if callee.joined() == "sys::write" {
                    format!("f_sys__write({args})")
                } else if callee.joined() == "sys::write_n" {
                    format!("f_sys__write_n({args})")
                } else if callee.joined() == "sys::write_all" {
                    format!("f_sys__write_all({args})")
                } else {
                    format!("{}({args})", Self::symbol(&callee.joined()))
                }
            }
            ExprKind::IncDec { target, delta, prefix } => {
                let var = self.variable(target); let op = if *delta > 0 { "++" } else { "--" };
                if *prefix { format!("({op}{var})") } else { format!("({var}{op})") }
            }
            ExprKind::Group(inner) => format!("({})", self.expr(inner)?),
            ExprKind::Error => return Err("cannot generate native code for an erroneous expression".into()),
        })
    }
    fn ty_for_expr(&self, expr: &Expr) -> CType {
        self.analysis.types.get(&expr.id).copied().map(CType::of).unwrap_or(CType::F64)
    }
    fn emit_out(&mut self, values: &[Expr]) -> Result<(), String> {
        for value in values {
            let rendered = self.expr(value)?;
            let call = match self.ty_for_expr(value) {
                CType::Str => format!("printf(\"%s\", {rendered} ? {rendered} : \"\");"),
                CType::Ptr => format!("printf(\"%p\", {rendered});"),
                CType::Bool => format!("printf(\"%s\", {rendered} ? \"true\" : \"false\");"),
                _ => format!("printf(\"%g\", (double)({rendered}));"),
            };
            self.line(&call);
        }
        self.line("putchar('\\n');"); Ok(())
    }
    fn emit_line(&mut self, line: &crate::ast::Line) -> Result<(), String> {
        if line.lib.is_some() { return Err("native backend does not yet lower Fabric task/scheduler directives".into()); }
        for part in &line.parts {
            match &part.kind {
                PartKind::Assign { target, value, .. } => self.line(&format!("{} = {};", self.variable(target), self.expr(value)?)),
                PartKind::Compound { target, op, value } => self.line(&format!("{} {}= {};", self.variable(target), op.symbol(), self.expr(value)?)),
                PartKind::IncDec { target, delta } => self.line(&format!("{}{};", self.variable(target), if *delta > 0 { "++" } else { "--" })),
                PartKind::Out { operands } => self.emit_out(operands)?,
                PartKind::Return { value: Some(value) } => self.line(&format!("return {};", self.expr(value)?)),
                PartKind::Return { value: None } => self.line("return;"),
                PartKind::Expr(expr) => {
                    if let ExprKind::Call { callee, args } = &expr.kind {
                        if callee.joined() == "io::push" && args.len() == 1 {
                            let value = self.expr(&args[0])?;
                            let sink = self.emit_sink.as_deref().unwrap_or("stdout");
                            self.line(&format!("fwrite({value}, 1, strlen({value}), {sink});"));
                        } else { self.line(&format!("(void)({});", self.expr(expr)?)); }
                    } else { self.line(&format!("(void)({});", self.expr(expr)?)); }
                },
                PartKind::Borrow { .. } => return Err("native backend does not yet lower explicit borrow/release instructions".into()),
            }
        }
        Ok(())
    }
    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match &stmt.kind {
            StmtKind::Line(line) => self.emit_line(line),
            StmtKind::If { cond, then_block, else_block } => {
                self.line(&format!("if ({}) {{", self.expr(cond)?)); self.indent += 1; self.emit_block(then_block)?; self.indent -= 1;
                if let Some(other) = else_block { self.line("} else {"); self.indent += 1; self.emit_block(other)?; self.indent -= 1; }
                self.line("}"); Ok(())
            }
            StmtKind::While { cond, body } => {
                self.line(&format!("while ({}) {{", self.expr(cond)?)); self.indent += 1; self.emit_block(body)?; self.indent -= 1; self.line("}"); Ok(())
            }
            StmtKind::Emit { .. } => Err("native C backend does not yet support the length-carrying Fabric string ABI required for explicit io::push/sys::draw; use the verified VM backend".into()),
        }
    }
    fn emit_block(&mut self, block: &Block) -> Result<(), String> { for stmt in &block.stmts { self.emit_stmt(stmt)?; } Ok(()) }
    fn collect_locals(&self, function: &FunctionDef) -> BTreeMap<String, CType> {
        fn scan(emitter: &Emitter<'_>, block: &Block, found: &mut BTreeMap<String, CType>) {
            for stmt in &block.stmts {
                match &stmt.kind {
                    StmtKind::Line(line) => for part in &line.parts {
                        let (target, explicit, value) = match &part.kind {
                            PartKind::Assign { target, ty, value, .. } => (Some(target), ty.map(|t| t.ty), Some(value)),
                            PartKind::Compound { target, value, .. } => (Some(target), None, Some(value)),
                            PartKind::IncDec { target, .. } | PartKind::Borrow { target, .. } => (Some(target), None, None),
                            _ => (None, None, None),
                        };
                        if let Some(target) = target {
                            if emitter.analysis.scopes.get(&target.id).copied().unwrap_or(Scope::Local) == Scope::Local {
                                let ty = explicit.map(CType::of).or_else(|| value.map(|v| emitter.ty_for_expr(v))).unwrap_or(CType::F64);
                                found.entry(emitter.variable(target)).or_insert(ty);
                            }
                        }
                    },
                    StmtKind::If { then_block, else_block, .. } => { scan(emitter, then_block, found); if let Some(other) = else_block { scan(emitter, other, found); } },
                    StmtKind::While { body, .. } | StmtKind::Emit { body, .. } => scan(emitter, body, found),
                }
            }
        }
        let mut found = BTreeMap::new(); scan(self, &function.body, &mut found); found
    }
    fn emit_function(&mut self, function: &FunctionDef) -> Result<(), String> {
        let info = self.analysis.functions.get(&function.name.joined()).ok_or_else(|| format!("missing semantic signature for `{}`", function.name.joined()))?;
        let ret = if info.ret == Ty::Nil { CType::Void } else { CType::of(info.ret) };
        let params = function.params.iter().map(|p| {
            let ty = info.params.iter().find(|(name, _)| name == &p.name.name).and_then(|(_, ty)| *ty).or_else(|| p.ty.map(|t| t.ty)).map(CType::of).unwrap_or(CType::F64);
            format!("{} {}", ty.c(), Self::var_symbol("v_", &p.name.name))
        }).collect::<Vec<_>>().join(", ");
        self.line(&format!("{} {}({}) {{", ret.c(), Self::symbol(&function.name.joined()), if params.is_empty() { "void" } else { &params }));
        self.indent += 1;
        for (name, ty) in self.collect_locals(function) {
            if function.params.iter().any(|param| name == Self::var_symbol("v_", &param.name.name)) { continue; }
            self.line(&format!("{} {} = {};", ty.c(), name, match ty { CType::Str | CType::Ptr => "NULL", CType::Bool => "false", _ => "0" }));
        }
        self.emit_block(&function.body)?;
        if ret == CType::Void { self.line("return;"); }
        self.indent -= 1; self.line("}"); self.line(""); Ok(())
    }
}

pub fn emit_c(program: &AstProgram, analysis: &Analysis) -> Result<String, String> {
    let mut emitter = Emitter { analysis, out: String::new(), indent: 0, emit_sink: None };
    emitter.line("#include <stdbool.h>"); emitter.line("#include <stdint.h>"); emitter.line("#include <stdio.h>");
    emitter.line("#include <math.h>"); emitter.line("#include <string.h>");
    emitter.line("#ifdef _WIN32"); emitter.line("#include <io.h>");
    emitter.line("#else"); emitter.line("#include <unistd.h>"); emitter.line("#endif");
    emitter.line("");
    emitter.line("static double f_sys__write(double fd, const char *data) {");
    emitter.indent += 1;
    emitter.line("if (!isfinite(fd) || fd < 0 || fd > 2147483647.0 || floor(fd) != fd || !data) return -1;");
    emitter.line("size_t length = strlen(data);");
    emitter.line("#ifdef _WIN32");
    emitter.line("return (double)_write((int)fd, data, (unsigned int)length);");
    emitter.line("#else");
    emitter.line("return (double)write((int)fd, data, length);");
    emitter.line("#endif");
    emitter.indent -= 1;
    emitter.line("}"); emitter.line("");
    emitter.line("static double f_sys__write_n(double fd, const char *data, double count) {");
    emitter.indent += 1;
    emitter.line("if (!isfinite(fd) || fd < 0 || fd > 2147483647.0 || floor(fd) != fd || !data || !isfinite(count) || count < 0 || count > (double)SIZE_MAX || floor(count) != count) return -1;");
    emitter.line("size_t length = (size_t)count;");
    emitter.line("if (length > strlen(data)) return -1;");
    emitter.line("#ifdef _WIN32");
    emitter.line("return (double)_write((int)fd, data, (unsigned int)(length > UINT32_MAX ? UINT32_MAX : length));");
    emitter.line("#else");
    emitter.line("return (double)write((int)fd, data, length);");
    emitter.line("#endif");
    emitter.indent -= 1;
    emitter.line("}"); emitter.line("");
    emitter.line("static double f_sys__write_all(double fd, const char *data, double count) {");
    emitter.indent += 1;
    emitter.line("if (!isfinite(fd) || fd < 0 || fd > 2147483647.0 || floor(fd) != fd || !data || !isfinite(count) || count < 0 || count > (double)SIZE_MAX || floor(count) != count) return -1;");
    emitter.line("size_t length = (size_t)count;");
    emitter.line("if (length > strlen(data)) return -1;");
    emitter.line("size_t offset = 0;");
    emitter.line("while (offset < length) {");
    emitter.indent += 1;
    emitter.line("#ifdef _WIN32");
    emitter.line("unsigned int chunk = (unsigned int)((length - offset) > UINT32_MAX ? UINT32_MAX : (length - offset));");
    emitter.line("int written = _write((int)fd, data + offset, chunk);");
    emitter.line("#else");
    emitter.line("ssize_t written = write((int)fd, data + offset, length - offset);");
    emitter.line("#endif");
    emitter.line("if (written <= 0) return -1;");
    emitter.line("offset += (size_t)written;");
    emitter.indent -= 1;
    emitter.line("}");
    emitter.line("return (double)offset;");
    emitter.indent -= 1;
    emitter.line("}"); emitter.line("");
    for (name, info) in &analysis.globals {
        let ty = info.declared.or_else(|| analysis.exit_globals.get(name).map(|v| v.0)).unwrap_or(Ty::Num);
        let cty = CType::of(ty);
        let init = match cty { CType::Str | CType::Ptr => "NULL", CType::Bool => "false", _ => "0" };
        emitter.line(&format!("static {} {} = {};", cty.c(), Emitter::var_symbol("g_", name), init));
    }
    if !analysis.globals.is_empty() { emitter.line(""); }
    let functions = program.functions().collect::<Vec<_>>();
    for function in &functions {
        let info = analysis.functions.get(&function.name.joined()).ok_or_else(|| format!("missing signature for `{}`", function.name.joined()))?;
        let params = function.params.iter().map(|p| {
            let ty = info.params.iter().find(|(name, _)| name == &p.name.name).and_then(|(_, ty)| *ty).or_else(|| p.ty.map(|t| t.ty)).map(CType::of).unwrap_or(CType::F64);
            format!("{} {}", ty.c(), Emitter::var_symbol("v_", &p.name.name))
        }).collect::<Vec<_>>().join(", ");
        emitter.line(&format!("{} {}({});", (if info.ret == Ty::Nil { CType::Void } else { CType::of(info.ret) }).c(), Emitter::symbol(&function.name.joined()), if params.is_empty() { "void".into() } else { params }));
    }
    if !functions.is_empty() { emitter.line(""); }
    for function in functions { emitter.emit_function(function)?; }
    emitter.line("int main(void) {"); emitter.indent += 1;
    for module in &program.modules { for item in &module.items { if let Item::Stmt(stmt) = item { emitter.emit_stmt(stmt)?; } } }
    emitter.line("return 0;"); emitter.indent -= 1; emitter.line("}");
    Ok(emitter.out)
}
