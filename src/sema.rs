// custom compiler - trademarked by wudk

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ast::*;
use crate::diag::{closest, Diagnostic, Diagnostics};
use crate::natives::{Native, NATIVES, RESERVED_NAMESPACES};
use crate::span::{NodeId, Span};
use crate::types::{BinOp, Scope, Ty};
use crate::value::{eval_binary, eval_neg, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum CallTarget {
    User(String),
    Native(Native),
    Yield,
    Dispatch,
    Release,
}

#[derive(Clone, Debug)]
pub struct FnInfo {
    pub name: String,
    pub params: Vec<(String, Option<Ty>)>,
    pub declared_ret: Option<Ty>,
    pub ret: Ty,
    pub yields: bool,
    pub span: Span,
    pub module: usize,
}

#[derive(Clone, Debug)]
pub struct GlobalInfo {
    pub declared: Option<Ty>,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub functions: BTreeMap<String, FnInfo>,
    pub globals: BTreeMap<String, GlobalInfo>,
    pub scopes: HashMap<NodeId, Scope>,
    pub calls: HashMap<NodeId, CallTarget>,
    pub types: HashMap<NodeId, Ty>,
    pub exit_globals: BTreeMap<String, (Ty, Option<Ty>)>,
    pub import_aliases: BTreeMap<String, String>,
    pub import_namespaces: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Init {
    Yes,
    Maybe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Borrow {
    No,
    Yes,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
struct VarState {
    ty: Ty,
    declared: Option<Ty>,
    init: Init,
    borrow: Borrow,
    borrow_span: Option<Span>,
}

#[derive(Clone, Debug, PartialEq)]
struct Flow {
    vars: BTreeMap<String, VarState>,
    reachable: bool,
}

fn join_borrow(a: Borrow, b: Borrow) -> Borrow {
    if a == b { a } else { Borrow::Unknown }
}

fn join_flow(a: Flow, b: Flow) -> Flow {
    if !a.reachable {
        return b;
    }
    if !b.reachable {
        return a;
    }
    let mut vars = BTreeMap::new();
    for (name, left) in &a.vars {
        match b.vars.get(name) {
            Some(right) => {
                vars.insert(
                    name.clone(),
                    VarState {
                        ty: left.ty.join(right.ty),
                        declared: if left.declared == right.declared { left.declared } else { None },
                        init: if left.init == Init::Yes && right.init == Init::Yes {
                            Init::Yes
                        } else {
                            Init::Maybe
                        },
                        borrow: join_borrow(left.borrow, right.borrow),
                        borrow_span: left.borrow_span.or(right.borrow_span),
                    },
                );
            }
            None => {
                let mut state = left.clone();
                state.init = Init::Maybe;
                vars.insert(name.clone(), state);
            }
        }
    }
    for (name, right) in &b.vars {
        if !a.vars.contains_key(name) {
            let mut state = right.clone();
            state.init = Init::Maybe;
            vars.insert(name.clone(), state);
        }
    }
    Flow { vars, reachable: true }
}

struct Binding {
    target: String,
    span: Span,
    legacy: bool,
    used: bool,
}

#[derive(Default)]
struct ModuleImports {
    aliases: HashMap<String, Binding>,
    namespaces: Vec<Binding>,
}

struct Cx {
    in_function: bool,
    ret_decl: Option<Ty>,
    flow: Flow,
    returns: Vec<Ty>,
}

struct Lookup {
    scope: Scope,
    state: VarState,
    tracked: bool,
}

struct Sema<'a> {
    modules: &'a [Module],
    diags: &'a mut Diagnostics,
    out: Analysis,
    imports: Vec<ModuleImports>,
    module: usize,
    defs: HashMap<String, (&'a FunctionDef, usize)>,
    analyzed: HashSet<String>,
    in_progress: HashSet<String>,
    inferred: HashMap<String, Ty>,
    cx: Cx,
    silent: u32,
    repl: bool,
    released: HashSet<String>,
}

fn builtin(name: &str) -> Option<CallTarget> {
    match name {
        "wait" | "yield" => Some(CallTarget::Yield),
        "run" | "dispatch" => Some(CallTarget::Dispatch),
        "clean" | "release" => Some(CallTarget::Release),
        _ => None,
    }
}

pub fn const_value(expr: &Expr) -> Option<Value> {
    match &expr.kind {
        ExprKind::Number(n) => Some(Value::Num(*n)),
        ExprKind::Str(s) => Some(Value::Text(s.as_str().into())),
        ExprKind::Bool(b) => Some(Value::Bool(*b)),
        ExprKind::Nil => Some(Value::Nil),
        ExprKind::Group(inner) => const_value(inner),
        ExprKind::Unary { op: UnOp::Neg, operand } => eval_neg(const_value(operand)?).ok(),
        ExprKind::Unary { op: UnOp::Not, operand } => match const_value(operand)? {
            Value::Bool(b) => Some(Value::Bool(!b)),
            _ => None,
        },
        ExprKind::Binary { op, lhs, rhs } if !op.is_logical() => {
            eval_binary(*op, const_value(lhs)?, const_value(rhs)?).ok()
        }
        _ => None,
    }
}

pub fn binary_type(op: BinOp, a: Ty, b: Ty) -> Option<Ty> {
    let numeric = |t: Ty| matches!(t, Ty::Num | Ty::Any);
    let boolean = |t: Ty| matches!(t, Ty::Bool | Ty::Any);
    match op {
        BinOp::Eq | BinOp::Ne => Some(Ty::Bool),
        BinOp::Add => match (a, b) {
            (Ty::Num, Ty::Num) | (Ty::Any, Ty::Num) | (Ty::Num, Ty::Any) => Some(Ty::Num),
            (Ty::Str, Ty::Str) | (Ty::Any, Ty::Str) | (Ty::Str, Ty::Any) => Some(Ty::Str),
            (Ty::Any, Ty::Any) => Some(Ty::Any),
            _ => None,
        },
        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod | BinOp::Pow => {
            (numeric(a) && numeric(b)).then_some(Ty::Num)
        }
        BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
            (numeric(a) && numeric(b)).then_some(Ty::Bool)
        }
        BinOp::And | BinOp::Or => (boolean(a) && boolean(b)).then_some(Ty::Bool),
        BinOp::Coalesce => Some(match a {
            Ty::Nil => b,
            Ty::Any => Ty::Any,
            other => other,
        }),
    }
}

pub fn analyze(
    modules: &[Module],
    prelude: Option<&Analysis>,
    diags: &mut Diagnostics,
) -> Analysis {
    let repl = prelude.is_some();
    let mut out = prelude.cloned().unwrap_or_default();
    out.scopes.clear();
    out.calls.clear();
    out.types.clear();

    let mut seeded = ModuleImports::default();
    if let Some(prelude) = prelude {
        for (alias, target) in &prelude.import_aliases {
            seeded.aliases.insert(
                alias.clone(),
                Binding {
                    target: target.clone(),
                    span: Span::default(),
                    legacy: true,
                    used: true,
                },
            );
        }
        for ns in &prelude.import_namespaces {
            seeded.namespaces.push(Binding {
                target: ns.clone(),
                span: Span::default(),
                legacy: true,
                used: true,
            });
        }
    }

    let mut flow = Flow {
        vars: BTreeMap::new(),
        reachable: true,
    };
    for (name, (ty, declared)) in &out.exit_globals {
        flow.vars.insert(
            name.clone(),
            VarState {
                ty: *ty,
                declared: *declared,
                init: Init::Yes,
                borrow: Borrow::Unknown,
                borrow_span: None,
            },
        );
    }

    let mut sema = Sema {
        modules,
        diags,
        out,
        imports: Vec::new(),
        module: 0,
        defs: HashMap::new(),
        analyzed: HashSet::new(),
        in_progress: HashSet::new(),
        inferred: HashMap::new(),
        cx: Cx {
            in_function: false,
            ret_decl: None,
            flow,
            returns: Vec::new(),
        },
        silent: 0,
        repl,
        released: HashSet::new(),
    };

    for index in 0..modules.len() {
        let mut table = ModuleImports::default();
        if index == 0 {
            table = seeded_clone(&seeded);
        }
        sema.imports.push(table);
    }
    if modules.is_empty() {
        sema.imports.push(seeded);
    }

    sema.collect_imports();
    sema.collect_functions();
    sema.collect_globals();
    sema.run();
    sema.finish()
}

fn seeded_clone(source: &ModuleImports) -> ModuleImports {
    let mut table = ModuleImports::default();
    for (alias, binding) in &source.aliases {
        table.aliases.insert(
            alias.clone(),
            Binding {
                target: binding.target.clone(),
                span: binding.span,
                legacy: true,
                used: true,
            },
        );
    }
    for binding in &source.namespaces {
        table.namespaces.push(Binding {
            target: binding.target.clone(),
            span: binding.span,
            legacy: true,
            used: true,
        });
    }
    table
}

impl<'a> Sema<'a> {
    fn err(&mut self, code: &'static str, span: Span, message: impl Into<String>) -> &mut Diagnostic {
        self.diags.error(code, span, message)
    }

    fn warn(&mut self, code: &'static str, span: Span, message: impl Into<String>) -> &mut Diagnostic {
        self.diags.warning(code, span, message)
    }

    fn collect_imports(&mut self) {
        for (index, module) in self.modules.iter().enumerate() {
            for item in &module.items {
                let Item::Import(import) = item else { continue };
                let legacy = import.style == ImportStyle::Legacy;
                let table = &mut self.imports[index];
                match &import.decl {
                    ImportDecl::Namespace(path) => table.namespaces.push(Binding {
                        target: path.joined(),
                        span: import.span,
                        legacy,
                        used: false,
                    }),
                    ImportDecl::Alias { alias, target } => {
                        table.aliases.insert(
                            alias.name.clone(),
                            Binding {
                                target: target.joined(),
                                span: import.span,
                                legacy,
                                used: false,
                            },
                        );
                    }
                    ImportDecl::Items { items, from } => {
                        for item in items {
                            let target = match from {
                                Some(prefix) => format!("{}::{}", prefix.joined(), item.path.joined()),
                                None => item.path.joined(),
                            };
                            let local = match &item.alias {
                                Some(alias) => alias.name.clone(),
                                None if item.path.at => format!("@{}", item.path.last()),
                                None => item.path.last().to_string(),
                            };
                            table.aliases.insert(
                                local,
                                Binding {
                                    target,
                                    span: item.span,
                                    legacy,
                                    used: false,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    fn collect_functions(&mut self) {
        let modules = self.modules;
        for (module_index, module) in modules.iter().enumerate() {
            for item in &module.items {
                let Item::Function(def) = item else { continue };
                let name = def.name.joined();

                if def.name.single().and_then(builtin).is_some() {
                    self.err(
                        "E0406",
                        def.name.span,
                        format!("cannot define `{name}`: it is a builtin"),
                    );
                    continue;
                }
                if Native::lookup(&name).is_some()
                    || def
                        .name
                        .segments
                        .first()
                        .map(|first| {
                            def.name.segments.len() > 1
                                && RESERVED_NAMESPACES.contains(&first.name.as_str())
                        })
                        .unwrap_or(false)
                {
                    self.err(
                        "E0407",
                        def.name.span,
                        format!("cannot define `{name}`: the `fs` namespace is reserved for native functions"),
                    );
                    continue;
                }
                if let Some(existing) = self.out.functions.get(&name) {
                    if !self.repl || self.defs.contains_key(&name) {
                        let first = existing.span;
                        self.err("E0408", def.name.span, format!("function `{name}` is already defined"))
                            .label(first, "first defined here");
                        continue;
                    }
                }

                let mut params: Vec<(String, Option<Ty>)> = Vec::new();
                for param in &def.params {
                    if params.iter().any(|(existing, _)| *existing == param.name.name) {
                        self.err(
                            "E0207",
                            param.name.span,
                            format!("duplicate parameter `${}`", param.name.name),
                        );
                    }
                    if param.name.name == "now" {
                        self.err("E0211", param.name.span, "`$now` is read-only and cannot be a parameter");
                    }
                    params.push((param.name.name.clone(), param.ty.map(|t| t.ty)));
                }

                let yields = block_yields(&def.body);
                self.out.functions.insert(
                    name.clone(),
                    FnInfo {
                        name: name.clone(),
                        params,
                        declared_ret: def.ret.map(|t| t.ty),
                        ret: def.ret.map(|t| t.ty).unwrap_or(Ty::Any),
                        yields,
                        span: def.span,
                        module: module_index,
                    },
                );
                self.defs.insert(name, (def, module_index));
            }
        }
    }

    fn collect_globals(&mut self) {
        let mut found: Vec<(String, Option<Ty>, Span)> = Vec::new();
        for module in self.modules {
            let mut block = Block {
                stmts: Vec::new(),
                span: module.span,
            };
            block.stmts = module
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Stmt(stmt) => Some(stmt.clone()),
                    _ => None,
                })
                .collect();
            walk_block(&block, &mut |stmt| {
                if let StmtKind::Line(line) = &stmt.kind {
                    for part in &line.parts {
                        if let PartKind::Assign { target, ty, .. } = &part.kind {
                            if !target.state && target.name != "now" {
                                found.push((target.name.clone(), ty.map(|t| t.ty), target.span));
                            }
                        }
                    }
                }
            });
        }
        let mut conflicted: HashSet<String> = HashSet::new();
        for (name, declared, span) in found {
            match self.out.globals.get_mut(&name) {
                Some(existing) => {
                    if let (Some(a), Some(b)) = (existing.declared, declared) {
                        if a != b {
                            conflicted.insert(name.clone());
                        }
                    } else if existing.declared.is_none() && declared.is_some() && !self.repl {
                        existing.declared = declared;
                    }
                }
                None => {
                    self.out.globals.insert(name, GlobalInfo { declared, span });
                }
            }
        }
        for name in conflicted {
            if let Some(info) = self.out.globals.get_mut(&name) {
                info.declared = None;
            }
        }
    }

    fn run(&mut self) {
        let modules = self.modules;
        for (index, module) in modules.iter().enumerate() {
            self.module = index;
            for item in &module.items {
                if let Item::Stmt(stmt) = item {
                    self.stmt(stmt);
                }
            }
        }
        let names: Vec<String> = self
            .modules
            .iter()
            .flat_map(|module| {
                module.items.iter().filter_map(|item| match item {
                    Item::Function(def) => Some(def.name.joined()),
                    _ => None,
                })
            })
            .collect();
        for name in names {
            self.analyze_function(&name);
        }
        self.module = self.modules.len().saturating_sub(1);
    }

    fn finish(mut self) -> Analysis {
        let table_count = self.imports.len();
        for index in 0..table_count {
            let mut unused: Vec<(Span, String)> = Vec::new();
            for (alias, binding) in &self.imports[index].aliases {
                if !binding.used && !binding.legacy {
                    unused.push((binding.span, format!("unused import `{alias}`")));
                }
            }
            for binding in &self.imports[index].namespaces {
                if !binding.used && !binding.legacy {
                    unused.push((binding.span, format!("unused namespace `{}`", binding.target)));
                }
            }
            unused.sort_by_key(|(span, _)| span.start);
            for (span, message) in unused {
                self.warn("W0203", span, message);
            }
        }

        self.out.exit_globals = self
            .cx
            .flow
            .vars
            .iter()
            .filter(|(_, state)| state.init == Init::Yes || self.repl)
            .map(|(name, state)| (name.clone(), (state.ty, state.declared)))
            .collect();

        if let Some(last) = self.imports.last() {
            for (alias, binding) in &last.aliases {
                self.out.import_aliases.insert(alias.clone(), binding.target.clone());
            }
            for binding in &last.namespaces {
                if !self.out.import_namespaces.contains(&binding.target) {
                    self.out.import_namespaces.push(binding.target.clone());
                }
            }
        }

        for (name, ty) in &self.inferred {
            if let Some(info) = self.out.functions.get_mut(name) {
                info.ret = info.declared_ret.unwrap_or(*ty);
            }
        }
        self.out
    }

    fn lookup_canonical(&self, name: &str) -> Option<CallTarget> {
        if let Some(native) = Native::lookup(name) {
            return Some(CallTarget::Native(native));
        }
        if self.out.functions.contains_key(name) {
            return Some(CallTarget::User(name.to_string()));
        }
        None
    }

    fn mark_alias(&mut self, name: &str) -> Option<String> {
        let table = self.imports.get_mut(self.module)?;
        let binding = table.aliases.get_mut(name)?;
        binding.used = true;
        Some(binding.target.clone())
    }

    fn resolve_callee(&mut self, path: &Path) -> Option<CallTarget> {
        let segments: Vec<&str> = path.segments.iter().map(|s| s.name.as_str()).collect();
        if segments.len() == 1 {
            let name = segments[0];
            if let Some(target) = builtin(name) {
                return Some(target);
            }
            if let Some(target) = self.mark_alias(name) {
                return self.lookup_canonical(&target);
            }
            if let Some(found) = self.lookup_canonical(name) {
                return Some(found);
            }
            let count = self.imports.get(self.module).map(|t| t.namespaces.len()).unwrap_or(0);
            for index in (0..count).rev() {
                let namespace = self.imports[self.module].namespaces[index].target.clone();
                let candidate = format!("{namespace}::{name}");
                if let Some(found) = self.lookup_canonical(&candidate) {
                    self.imports[self.module].namespaces[index].used = true;
                    return Some(found);
                }
            }
            return None;
        }
        let head = segments[0];
        let prefix = self.mark_alias(head).unwrap_or_else(|| head.to_string());
        let canonical = format!("{prefix}::{}", segments[1..].join("::"));
        self.lookup_canonical(&canonical)
    }

    fn callable_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.out.functions.keys().cloned().collect();
        names.extend(NATIVES.iter().map(|sig| sig.name.to_string()));
        if let Some(table) = self.imports.get(self.module) {
            names.extend(table.aliases.keys().cloned());
        }
        names
    }

    fn ret_type(&mut self, name: &str) -> Ty {
        let Some(info) = self.out.functions.get(name) else {
            return Ty::Any;
        };
        if let Some(declared) = info.declared_ret {
            return declared;
        }
        if let Some(ty) = self.inferred.get(name) {
            return *ty;
        }
        if !self.defs.contains_key(name) {
            return info.ret;
        }
        if self.silent > 0 || self.in_progress.contains(name) {
            return Ty::Any;
        }
        self.analyze_function(name);
        self.inferred.get(name).copied().unwrap_or(Ty::Any)
    }

    fn analyze_function(&mut self, name: &str) {
        if self.analyzed.contains(name) {
            return;
        }
        let Some(&(def, module)) = self.defs.get(name) else {
            return;
        };
        self.analyzed.insert(name.to_string());
        self.in_progress.insert(name.to_string());

        let mut vars = BTreeMap::new();
        for param in &def.params {
            let declared = param.ty.map(|t| t.ty);
            vars.insert(
                param.name.name.clone(),
                VarState {
                    ty: declared.unwrap_or(Ty::Any),
                    declared,
                    init: Init::Yes,
                    borrow: Borrow::No,
                    borrow_span: None,
                },
            );
        }
        let saved_cx = std::mem::replace(
            &mut self.cx,
            Cx {
                in_function: true,
                ret_decl: def.ret.map(|t| t.ty),
                flow: Flow { vars, reachable: true },
                returns: Vec::new(),
            },
        );
        let saved_module = std::mem::replace(&mut self.module, module);
        let saved_silent = std::mem::replace(&mut self.silent, 0);

        self.block(&def.body);

        let falls_through = self.cx.flow.reachable;
        let mut returns = std::mem::take(&mut self.cx.returns);
        if falls_through {
            if let Some(declared) = def.ret {
                self.err(
                    "E0308",
                    def.end,
                    format!(
                        "function `{name}` is declared to return $[{}] but can finish without returning",
                        declared.ty
                    ),
                )
                .label(declared.span, "declared here");
            }
            returns.push(Ty::Nil);
        }
        let inferred = match def.ret {
            Some(declared) => declared.ty,
            None => returns.into_iter().reduce(Ty::join).unwrap_or(Ty::Nil),
        };
        self.inferred.insert(name.to_string(), inferred);

        self.silent = saved_silent;
        self.module = saved_module;
        self.cx = saved_cx;
        self.in_progress.remove(name);
    }

    fn block(&mut self, block: &Block) {
        let mut warned = false;
        for stmt in &block.stmts {
            if !self.cx.flow.reachable && !warned {
                warned = true;
                self.warn("W0201", stmt.span, "unreachable code")
                    .note("a previous `return` always runs before this statement");
            }
            self.stmt(stmt);
        }
    }

    fn condition(&mut self, expr: &Expr, what: &str) {
        let ty = self.expr(expr);
        if !matches!(ty, Ty::Bool | Ty::Any) {
            self.err("E0303", expr.span, format!("{what} must be a bool, found {ty}"))
                .note("Fabric has no truthiness; compare explicitly, for example `$count > 0`");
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
                self.condition(cond, "an `if` condition");
                let before = self.cx.flow.clone();
                self.block(then_block);
                let after_then = std::mem::replace(&mut self.cx.flow, before);
                if let Some(other) = else_block {
                    self.block(other);
                }
                let after_else = self.cx.flow.clone();
                self.cx.flow = join_flow(after_then, after_else);
            }
            StmtKind::While { cond, body } => {
                let mut head = self.cx.flow.clone();
                for _ in 0..8 {
                    self.cx.flow = head.clone();
                    let mark = self.diags.len();
                    self.silent += 1;
                    self.condition(cond, "a `while` condition");
                    self.block(body);
                    self.silent -= 1;
                    self.diags.truncate(mark);
                    let next = join_flow(head.clone(), self.cx.flow.clone());
                    if next == head {
                        break;
                    }
                    head = next;
                }
                self.cx.flow = head;
                self.condition(cond, "a `while` condition");
                let exit = self.cx.flow.clone();
                self.block(body);
                self.cx.flow = exit;
            }
        }
    }

    fn line(&mut self, line: &Line) {
        let lib = line.lib.map(|l| l.kind);
        let mut skips: Vec<Flow> = Vec::new();
        for part in &line.parts {
            self.part(part, lib);
            if part.joiner.is_some() {
                skips.push(self.cx.flow.clone());
            }
        }
        for skip in skips {
            let current = std::mem::replace(
                &mut self.cx.flow,
                Flow {
                    vars: BTreeMap::new(),
                    reachable: false,
                },
            );
            self.cx.flow = join_flow(current, skip);
        }
    }

    fn part(&mut self, part: &Part, lib: Option<LibKind>) {
        match &part.kind {
            PartKind::Assign { target, ty, value } => {
                let value_ty = self.expr(value);
                self.assign(target, *ty, value_ty);
            }
            PartKind::Compound { target, op, value } => {
                let rhs = self.expr(value);
                self.compound(target, *op, rhs, value);
            }
            PartKind::IncDec { target, delta } => {
                self.incdec(target, *delta);
            }
            PartKind::Out { operands } => {
                for operand in operands {
                    self.expr(operand);
                }
            }
            PartKind::Return { value } => self.return_stmt(part.span, value.as_ref()),
            PartKind::Borrow { target, acquire } => self.borrow(part.span, target, *acquire, lib),
            PartKind::Expr(expr) => match &expr.kind {
                ExprKind::Call { callee, args } => {
                    let ty = self.call(expr, callee, args, lib, true);
                    self.out.types.insert(expr.id, ty);
                }
                _ => self.condition(expr, "a check"),
            },
        }
    }

    fn return_stmt(&mut self, span: Span, value: Option<&Expr>) {
        if !self.cx.in_function {
            self.err("E0513", span, "return is only allowed inside def");
            if let Some(value) = value {
                self.expr(value);
            }
            return;
        }
        let ty = match value {
            Some(value) => self.expr(value),
            None => Ty::Nil,
        };
        if let Some(declared) = self.cx.ret_decl {
            if !declared.accepts(ty) {
                let at = value.map(|v| v.span).unwrap_or(span);
                let what = if value.is_some() {
                    format!("returns {ty}")
                } else {
                    "returns nothing".to_string()
                };
                self.err(
                    "E0307",
                    at,
                    format!("function {what} but is declared to return $[{declared}]"),
                );
            }
        }
        self.cx.returns.push(ty);
        self.cx.flow.reachable = false;
    }

    fn readonly(&mut self, var: &VarRef, action: &str) -> bool {
        if var.name == "now" || var.state {
            let what = if var.state {
                format!("`{var}` is read-only")
            } else {
                "`$now` is read-only".to_string()
            };
            self.err("E0211", var.span, format!("cannot {action}: {what}"));
            self.out.scopes.insert(var.id, Scope::Global);
            return true;
        }
        false
    }

    fn lookup(&self, name: &str) -> Option<Lookup> {
        if let Some(state) = self.cx.flow.vars.get(name) {
            return Some(Lookup {
                scope: if self.cx.in_function { Scope::Local } else { Scope::Global },
                state: state.clone(),
                tracked: true,
            });
        }
        if self.cx.in_function {
            if let Some(global) = self.out.globals.get(name) {
                return Some(Lookup {
                    scope: Scope::Global,
                    state: VarState {
                        ty: global.declared.unwrap_or(Ty::Any),
                        declared: global.declared,
                        init: Init::Yes,
                        borrow: Borrow::Unknown,
                        borrow_span: None,
                    },
                    tracked: false,
                });
            }
        }
        None
    }

    fn undefined(&mut self, var: &VarRef) {
        let mut names: Vec<&str> = self.cx.flow.vars.keys().map(String::as_str).collect();
        names.extend(self.out.globals.keys().map(String::as_str));
        names.retain(|name| *name != var.name);
        let suggestion = closest(&var.name, names.into_iter()).map(str::to_string);
        let later = if self.cx.in_function {
            None
        } else {
            self.out.globals.get(&var.name).map(|g| g.span)
        };
        let message = if self.released.contains(&var.name) {
            format!("`${}` was released and no longer exists", var.name)
        } else if later.is_some() {
            format!("`${}` is used before it is assigned", var.name)
        } else {
            format!("cannot find variable `${}`", var.name)
        };
        let diagnostic = self.err("E0201", var.span, message);
        if let Some(span) = later {
            diagnostic.label(span, "first assigned here");
        }
        if let Some(name) = suggestion {
            diagnostic.note(format!("a variable with a similar name exists: `${name}`"));
        }
    }

    fn require(&mut self, var: &VarRef) -> Option<Lookup> {
        match self.lookup(&var.name) {
            Some(found) => {
                self.out.scopes.insert(var.id, found.scope);
                if found.state.init == Init::Maybe {
                    self.warn(
                        "W0202",
                        var.span,
                        format!("`${}` may not be initialized on every path", var.name),
                    );
                }
                Some(found)
            }
            None => {
                self.undefined(var);
                self.out.scopes.insert(var.id, Scope::Global);
                None
            }
        }
    }

    fn read_var(&mut self, var: &VarRef) -> Ty {
        if var.name == "now" {
            if var.state {
                self.err("E0211", var.span, "`$now` has no borrow state");
            }
            self.out.scopes.insert(var.id, Scope::Global);
            return Ty::Num;
        }
        match self.require(var) {
            Some(found) if var.state => {
                let _ = found;
                Ty::Num
            }
            Some(found) => found.state.ty,
            None => Ty::Any,
        }
    }

    fn check_not_borrowed(&mut self, var: &VarRef, found: &Lookup, action: &str) {
        if found.state.borrow == Borrow::Yes {
            let origin = found.state.borrow_span;
            let diagnostic = self.err(
                "E0501",
                var.span,
                format!("cannot {action} `${}` while it is borrowed", var.name),
            );
            if let Some(origin) = origin {
                diagnostic.label(origin, "borrowed here");
            }
            diagnostic.note("release the borrow first with `%sched : $name <t, 0`");
        }
    }

    fn update(&mut self, name: &str, found: &Lookup, change: impl FnOnce(&mut VarState)) {
        if found.tracked {
            if let Some(state) = self.cx.flow.vars.get_mut(name) {
                change(state);
            }
        }
    }

    fn assign(&mut self, var: &VarRef, ann: Option<TypeAnn>, value_ty: Ty) {
        if self.readonly(var, "assign") {
            return;
        }
        let existing = self.cx.flow.vars.get(&var.name).cloned();
        let scope = if !self.cx.in_function {
            Scope::Global
        } else if ann.is_some() || existing.is_some() {
            Scope::Local
        } else if self.out.globals.contains_key(&var.name) {
            Scope::Global
        } else {
            Scope::Local
        };
        self.out.scopes.insert(var.id, scope);
        self.released.remove(&var.name);

        let global_declared = if scope == Scope::Global && existing.is_none() {
            self.out.globals.get(&var.name).and_then(|g| g.declared)
        } else {
            None
        };
        let previous = existing.as_ref().and_then(|s| s.declared).or(global_declared);
        let declared = ann.map(|a| a.ty).or(previous);

        if let (Some(a), Some(b)) = (ann.map(|a| a.ty), previous) {
            if a != b && !self.repl {
                self.warn(
                    "W0204",
                    var.span,
                    format!("`${}` is redeclared as $[{a}] (was $[{b}])", var.name),
                );
            }
        }
        if let Some(declared) = declared {
            if !declared.accepts(value_ty) {
                self.err(
                    "E0302",
                    var.span,
                    format!("`${}` is $[{declared}], it cannot hold {value_ty}", var.name),
                );
            }
        }
        if let Some(state) = &existing {
            if state.borrow == Borrow::Yes {
                let found = Lookup {
                    scope,
                    state: state.clone(),
                    tracked: true,
                };
                self.check_not_borrowed(var, &found, "assign to");
            }
        }
        if scope == Scope::Local || !self.cx.in_function {
            let (borrow, borrow_span) = existing
                .as_ref()
                .map(|s| (s.borrow, s.borrow_span))
                .unwrap_or((Borrow::No, None));
            self.cx.flow.vars.insert(
                var.name.clone(),
                VarState {
                    ty: declared.unwrap_or(value_ty),
                    declared,
                    init: Init::Yes,
                    borrow,
                    borrow_span,
                },
            );
        }
    }

    fn compound(&mut self, var: &VarRef, op: BinOp, rhs: Ty, value: &Expr) {
        if self.readonly(var, "modify") {
            return;
        }
        let Some(found) = self.require(var) else { return };
        self.check_not_borrowed(var, &found, "mutate");
        if op.is_division() || op == BinOp::Div {
            if let Some(Value::Num(z)) = const_value(value) {
                if z == 0.0 {
                    self.err("E0306", value.span, "division by zero");
                }
            }
        }
        let result = match binary_type(op, found.state.ty, rhs) {
            Some(ty) => ty,
            None => {
                self.err(
                    "E0301",
                    var.span.to(value.span),
                    format!(
                        "cannot use `{op}=` on {} and {rhs}",
                        found.state.ty
                    ),
                );
                Ty::Any
            }
        };
        if let Some(declared) = found.state.declared {
            if !declared.accepts(result) {
                self.err(
                    "E0302",
                    var.span,
                    format!("`${}` is $[{declared}], it cannot hold {result}", var.name),
                );
            }
        }
        let declared = found.state.declared;
        self.update(&var.name, &found, |state| state.ty = declared.unwrap_or(result));
    }

    fn incdec(&mut self, var: &VarRef, _delta: i8) -> Ty {
        if self.readonly(var, "modify") {
            return Ty::Num;
        }
        let Some(found) = self.require(var) else { return Ty::Num };
        self.check_not_borrowed(var, &found, "mutate");
        if !matches!(found.state.ty, Ty::Num | Ty::Any) {
            self.err(
                "E0309",
                var.span,
                format!("`${}` is {}, only numbers can be incremented", var.name, found.state.ty),
            );
        }
        self.update(&var.name, &found, |state| {
            if state.declared.is_none() {
                state.ty = Ty::Num;
            }
        });
        Ty::Num
    }

    fn borrow(&mut self, span: Span, var: &VarRef, acquire: bool, lib: Option<LibKind>) {
        let owner = if acquire { LibKind::Task } else { LibKind::Sched };
        if lib != Some(owner) {
            let what = if acquire { "borrow" } else { "release" };
            self.err("E0503", span, format!("{what} belongs to %{}", owner.name()))
                .note(format!("write `%{} : {var} {}`", owner.name(), if acquire { ">t, 1" } else { "<t, 0" }));
        }
        if self.readonly(var, "borrow") {
            return;
        }
        let Some(found) = self.require(var) else { return };
        self.update(&var.name, &found, |state| {
            if acquire {
                state.borrow = Borrow::Yes;
                state.borrow_span = Some(span);
            } else {
                state.borrow = Borrow::No;
                state.borrow_span = None;
            }
        });
    }

    fn havoc(&mut self) {
        if self.cx.in_function {
            return;
        }
        for state in self.cx.flow.vars.values_mut() {
            state.borrow = Borrow::Unknown;
            state.borrow_span = None;
            if state.declared.is_none() {
                state.ty = Ty::Any;
            }
        }
    }

    fn expr(&mut self, expr: &Expr) -> Ty {
        let ty = self.expr_inner(expr);
        self.out.types.insert(expr.id, ty);
        ty
    }

    fn expr_inner(&mut self, expr: &Expr) -> Ty {
        match &expr.kind {
            ExprKind::Number(_) => Ty::Num,
            ExprKind::Str(_) => Ty::Str,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Nil => Ty::Nil,
            ExprKind::Error => Ty::Any,
            ExprKind::Var(var) => self.read_var(var),
            ExprKind::Group(inner) => self.expr(inner),
            ExprKind::IncDec { target, delta, .. } => self.incdec(target, *delta),
            ExprKind::Unary { op, operand } => {
                let ty = self.expr(operand);
                match op {
                    UnOp::Neg => {
                        if !matches!(ty, Ty::Num | Ty::Any) {
                            self.err("E0301", expr.span, format!("cannot negate {ty}"));
                        }
                        Ty::Num
                    }
                    UnOp::Not => {
                        if !matches!(ty, Ty::Bool | Ty::Any) {
                            self.err("E0301", expr.span, format!("`not` needs a bool, found {ty}"))
                                .note("Fabric has no truthiness; compare explicitly");
                        }
                        Ty::Bool
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                self.binary(expr, *op, a, b, rhs)
            }
            ExprKind::Call { callee, args } => self.call(expr, callee, args, None, false),
        }
    }

    fn binary(&mut self, expr: &Expr, op: BinOp, a: Ty, b: Ty, rhs: &Expr) -> Ty {
        if op.is_division() {
            if let Some(Value::Num(z)) = const_value(rhs) {
                if z == 0.0 {
                    self.err("E0306", rhs.span, "division by zero")
                        .note("the divisor is always zero");
                }
            }
        }
        if op == BinOp::Coalesce && !matches!(a, Ty::Nil | Ty::Any) {
            self.warn(
                "W0206",
                expr.span,
                format!("left operand is {a} and can never be nil, so the fallback is never used"),
            );
        }
        if op.is_equality() && a.is_known() && b.is_known() && a != b && a != Ty::Nil && b != Ty::Nil {
            let always = if op == BinOp::Eq { "false" } else { "true" };
            self.warn(
                "W0205",
                expr.span,
                format!("comparing {a} with {b} is always {always}"),
            );
        }
        match binary_type(op, a, b) {
            Some(ty) => ty,
            None => {
                let diagnostic = self.err(
                    "E0301",
                    expr.span,
                    format!("cannot use `{op}` on {a} and {b}"),
                );
                match op {
                    BinOp::Add if a == Ty::Str || b == Ty::Str => {
                        diagnostic.note("`+` joins two strings or adds two numbers; use `out a, b` to print them together");
                    }
                    BinOp::And | BinOp::Or => {
                        diagnostic.note("`and` and `or` need bool operands");
                    }
                    BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                        diagnostic.note("ordering comparisons work on numbers only");
                    }
                    _ => {}
                }
                Ty::Any
            }
        }
    }

    fn need_statement_lib(
        &mut self,
        span: Span,
        name: &str,
        owner: LibKind,
        lib: Option<LibKind>,
        stmt: bool,
    ) {
        if !stmt {
            self.err("E0512", span, format!("`{name}` cannot be used inside an expression"));
        } else if lib != Some(owner) {
            self.err("E0503", span, format!("`{name}` belongs to %{}", owner.name()))
                .note(format!("write `%{} : {name}(...)`", owner.name()));
        }
    }

    fn check_arity(&mut self, span: Span, name: &str, expected: usize, got: usize) -> bool {
        if expected != got {
            self.err(
                "E0401",
                span,
                format!("`{name}` takes {expected} argument(s), got {got}"),
            );
            return false;
        }
        true
    }

    fn check_args(&mut self, name: &str, params: &[Option<Ty>], args: &[Expr], tys: &[Ty]) {
        for (index, ((param, arg), actual)) in params.iter().zip(args).zip(tys).enumerate() {
            if let Some(expected) = param {
                if !expected.accepts(*actual) {
                    self.err(
                        "E0305",
                        arg.span,
                        format!(
                            "argument {} of `{name}` must be {expected}, found {actual}",
                            index + 1
                        ),
                    );
                }
            }
        }
    }

    fn call(
        &mut self,
        expr: &Expr,
        callee: &Path,
        args: &[Expr],
        lib: Option<LibKind>,
        stmt: bool,
    ) -> Ty {
        let tys: Vec<Ty> = args.iter().map(|arg| self.expr(arg)).collect();
        let Some(target) = self.resolve_callee(callee) else {
            let name = callee.joined();
            let names = self.callable_names();
            let suggestion = closest(&name, names.iter().map(String::as_str)).map(str::to_string);
            let diagnostic = self.err("E0402", callee.span, format!("cannot find function `{name}`"));
            if let Some(found) = suggestion {
                diagnostic.note(format!("a function with a similar name exists: `{found}`"));
            }
            return Ty::Any;
        };
        self.out.calls.insert(expr.id, target.clone());

        match target {
            CallTarget::Yield => {
                self.need_statement_lib(expr.span, "yield", LibKind::Sync, lib, stmt);
                if !self.cx.in_function {
                    self.err("E0510", expr.span, "yield is only allowed inside def");
                }
                if self.check_arity(expr.span, "yield", 1, args.len()) {
                    self.check_args("yield", &[Some(Ty::Num)], args, &tys);
                }
                Ty::Nil
            }
            CallTarget::Dispatch => {
                self.need_statement_lib(expr.span, "dispatch", LibKind::Sched, lib, stmt);
                if self.cx.in_function {
                    self.err("E0511", expr.span, "dispatch is only allowed outside def");
                }
                if args.len() > 1 {
                    self.err("E0401", expr.span, "`dispatch` takes at most one time limit");
                } else {
                    self.check_args("dispatch", &[Some(Ty::Num)], args, &tys);
                }
                self.havoc();
                Ty::Nil
            }
            CallTarget::Release => {
                self.need_statement_lib(expr.span, "release", LibKind::Drop, lib, stmt);
                match args {
                    [Expr { kind: ExprKind::Var(var), .. }] if !var.state => {
                        self.release(var);
                    }
                    _ => {
                        self.err("E0403", expr.span, "release takes one $variable");
                    }
                }
                Ty::Nil
            }
            CallTarget::User(name) => {
                let info = self.out.functions.get(&name).cloned().unwrap();
                let spawn = stmt && lib == Some(LibKind::Task);
                if self.check_arity(expr.span, &name, info.params.len(), args.len()) {
                    let params: Vec<Option<Ty>> = info.params.iter().map(|(_, t)| *t).collect();
                    self.check_args(&name, &params, args, &tys);
                }
                if info.yields && !spawn {
                    self.err(
                        "E0404",
                        expr.span,
                        format!("`{name}` yields and cannot be called as a synchronous expression"),
                    )
                    .note(format!("start it with `%task : {name}(...)`"));
                }
                if spawn {
                    return Ty::Nil;
                }
                let ret = self.ret_type(&name);
                self.havoc();
                ret
            }
            CallTarget::Native(native) => {
                if stmt && lib == Some(LibKind::Task) {
                    self.err(
                        "E0405",
                        expr.span,
                        format!("`{}` is a native function and cannot be started as a task", native.name()),
                    );
                }
                let sig = native.sig();
                if self.check_arity(expr.span, native.name(), sig.params.len(), args.len()) {
                    let params: Vec<Option<Ty>> = sig.params.iter().map(|t| Some(*t)).collect();
                    self.check_args(native.name(), &params, args, &tys);
                }
                sig.ret
            }
        }
    }

    fn release(&mut self, var: &VarRef) {
        if self.readonly(var, "release") {
            return;
        }
        let Some(found) = self.require(var) else { return };
        self.check_not_borrowed(var, &found, "release");
        if found.tracked {
            self.cx.flow.vars.remove(&var.name);
            self.released.insert(var.name.clone());
        }
    }
}

fn block_yields(block: &Block) -> bool {
    let mut yields = false;
    walk_block(block, &mut |stmt| {
        if let StmtKind::Line(line) = &stmt.kind {
            for part in &line.parts {
                for expr in part_exprs(part) {
                    walk_expr(expr, &mut |node| {
                        if let ExprKind::Call { callee, .. } = &node.kind {
                            if matches!(callee.single(), Some("yield" | "wait")) {
                                yields = true;
                            }
                        }
                    });
                }
            }
        }
        if let StmtKind::If { cond, .. } | StmtKind::While { cond, .. } = &stmt.kind {
            walk_expr(cond, &mut |node| {
                if let ExprKind::Call { callee, .. } = &node.kind {
                    if matches!(callee.single(), Some("yield" | "wait")) {
                        yields = true;
                    }
                }
            });
        }
    });
    yields
}
