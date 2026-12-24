// custom compiler - trademarked by wudk

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::ast::*;
use crate::diag::{closest, Diagnostic, Diagnostics};
use crate::natives::{Kind, Native, NATIVES, RESERVED_NAMESPACES};
use crate::span::{NodeId, Span};
use crate::typedef::{result_info, result_ty, Body, Field, TypeInfo, Variant};
use crate::types::{user_type_name, BinOp, Scope, Ty};
use crate::value::{eval_binary, eval_neg, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum CallTarget {
    User(String),
    Native(Native),
    Record(String),
    Variant(String, usize),
    Yield,
    Dispatch,
    Release,
    Push,
}

#[derive(Clone, Debug)]
pub struct ParamInfo {
    pub name: String,
    pub ty: Option<Ty>,
    pub default: Option<Value>,
    pub label_only: bool,
    pub owned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Arg(usize),
    Default(Value),
}

#[derive(Clone, Debug)]
pub struct FnInfo {
    pub name: String,
    pub params: Vec<ParamInfo>,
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
    pub bindings: HashMap<NodeId, Vec<Slot>>,
    pub types: HashMap<NodeId, Ty>,
    pub exit_globals: BTreeMap<String, (Ty, Option<Ty>)>,
    pub import_aliases: BTreeMap<String, String>,
    pub import_namespaces: Vec<String>,
    pub records: BTreeMap<String, Rc<TypeInfo>>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moved {
    No,
    Yes,
    Maybe,
}

fn join_moved(a: Moved, b: Moved) -> Moved {
    if a == b { a } else { Moved::Maybe }
}

#[derive(Clone, Debug, PartialEq)]
struct VarState {
    ty: Ty,
    declared: Option<Ty>,
    init: Init,
    borrow: Borrow,
    borrow_span: Option<Span>,
    moved: Moved,
    moved_span: Option<Span>,
}

#[derive(Clone, Debug)]
struct Loan {
    name: String,
    exclusive: bool,
    span: Span,
}

#[derive(Clone, Debug, Default)]
struct Touch {
    reads: BTreeSet<String>,
    writes: BTreeSet<String>,
    calls: BTreeSet<String>,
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
                        moved: join_moved(left.moved, right.moved),
                        moved_span: left.moved_span.or(right.moved_span),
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
    emit: Vec<Ty>,
    loans: Vec<Loan>,
    unowned: HashSet<String>,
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
    if !matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Coalesce) {
        let lane_math = matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div);
        let kind = match (a, b) {
            (Ty::Vec(x), Ty::Vec(y)) => (x == y).then_some(Some(x)),
            (Ty::Vec(x), Ty::Num | Ty::Any) | (Ty::Num | Ty::Any, Ty::Vec(x)) => Some(Some(x)),
            _ => None,
        };
        if let Some(kind) = kind {
            return match kind {
                Some(x) if lane_math && (x.is_float() || op != BinOp::Div) => Some(Ty::Vec(x)),
                _ => None,
            };
        }
        if matches!(a, Ty::Vec(_)) || matches!(b, Ty::Vec(_)) {
            return None;
        }
    }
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
    out.records.entry(crate::typedef::RESULT.to_string()).or_insert_with(result_info);
    out.scopes.clear();
    out.calls.clear();
    out.bindings.clear();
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
                moved: Moved::No,
                moved_span: None,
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
            emit: Vec::new(),
            loans: Vec::new(),
            unowned: HashSet::new(),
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
    sema.collect_types();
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

    fn check_ann(&mut self, ann: TypeAnn) {
        let Ty::User(id) = ann.ty else { return };
        let name = user_type_name(id);
        if self.out.records.contains_key(&name) {
            return;
        }
        let names: Vec<String> = self.out.records.keys().cloned().collect();
        let suggestion = closest(&name, names.iter().map(String::as_str)).map(str::to_string);
        let diagnostic = self.err("E0420", ann.span, format!("unknown type `{name}`"));
        if let Some(found) = suggestion {
            diagnostic.suggest(ann.span, format!("$[{found}]"), format!("a type with a similar name exists: `{found}`"));
        }
    }

    fn collect_types(&mut self) {
        let modules = self.modules;
        let mut pending: Vec<(&'a Ident, Vec<&'a FieldDef>, Option<Vec<(&'a VariantDef, Vec<&'a FieldDef>)>>)> = Vec::new();
        for module in modules {
            for item in &module.items {
                match item {
                    Item::Struct(def) => pending.push((&def.name, def.fields.iter().collect(), None)),
                    Item::Enum(def) => pending.push((
                        &def.name,
                        Vec::new(),
                        Some(def.variants.iter().map(|variant| (variant, variant.fields.iter().collect())).collect()),
                    )),
                    _ => {}
                }
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        for (name, fields, variants) in pending {
            if name.name == crate::typedef::RESULT || self.out.functions.contains_key(&name.name) || (!self.repl && self.out.records.contains_key(&name.name) && !seen.contains(&name.name)) {
                self.err("E0422", name.span, format!("the name `{}` is already taken", name.name));
                continue;
            }
            if !seen.insert(name.name.clone()) {
                self.err("E0422", name.span, format!("type `{}` is already defined", name.name));
                continue;
            }
            let body = match variants {
                None => Body::Struct(self.build_fields(&fields)),
                Some(list) => Body::Enum(
                    list.into_iter()
                        .map(|(variant, fields)| Variant { name: variant.name.name.as_str().into(), fields: self.build_fields(&fields) })
                        .collect(),
                ),
            };
            self.out.records.insert(name.name.clone(), Rc::new(TypeInfo { name: name.name.as_str().into(), body }));
        }
        for module in modules {
            for item in &module.items {
                let fields: Vec<&FieldDef> = match item {
                    Item::Struct(def) => def.fields.iter().collect(),
                    Item::Enum(def) => def.variants.iter().flat_map(|variant| variant.fields.iter()).collect(),
                    _ => continue,
                };
                for field in fields {
                    if let Some(ann) = field.ty {
                        self.check_ann(ann);
                    }
                }
            }
        }
    }

    fn build_fields(&mut self, defs: &[&FieldDef]) -> Vec<Field> {
        let mut fields = Vec::new();
        for def in defs {
            let ty = def.ty.map(|ann| ann.ty);
            let default = match &def.default {
                None => None,
                Some(expr) => match const_value(expr) {
                    Some(value) => {
                        if let Some(expected) = ty {
                            if !expected.accepts(value.ty()) {
                                self.err("E0305", expr.span, format!("the default for `${}` must be {expected}, found {}", def.name.name, value.ty()));
                            }
                        }
                        Some(value)
                    }
                    None => {
                        self.err("E0413", expr.span, format!("the default for `${}` must be a constant", def.name.name));
                        None
                    }
                },
            };
            fields.push(Field { name: def.name.name.as_str().into(), ty, default, storage: def.storage });
        }
        fields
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
                        format!("cannot define `{name}`: this namespace is reserved for native functions"),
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

                let mut params: Vec<ParamInfo> = Vec::new();
                for param in &def.params {
                    if params.iter().any(|existing| existing.name == param.name.name) {
                        self.err(
                            "E0207",
                            param.name.span,
                            format!("duplicate parameter `${}`", param.name.name),
                        );
                    }
                    if param.name.name == "now" {
                        self.err("E0211", param.name.span, "`$now` is read-only and cannot be a parameter");
                    }
                    if let Some(ann) = param.ty {
                        self.check_ann(ann);
                    }
                    let ty = param.ty.map(|t| t.ty);
                    let default = param.default.as_ref().and_then(|expr| self.param_default(param, expr, ty));
                    if param.default.is_none() && params.last().is_some_and(|last| last.default.is_some()) {
                        self.err(
                            "E0414",
                            param.name.span,
                            format!("required parameter `${}` follows an optional parameter", param.name.name),
                        )
                        .note("parameters with defaults must come last");
                    }
                    params.push(ParamInfo { name: param.name.name.clone(), ty, default, label_only: false, owned: param.owned });
                }

                if let Some(ann) = def.ret {
                    self.check_ann(ann);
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

    fn param_default(&mut self, param: &Param, expr: &Expr, declared: Option<Ty>) -> Option<Value> {
        let Some(value) = const_value(expr) else {
            self.err(
                "E0413",
                expr.span,
                format!("the default for `${}` must be a constant", param.name.name),
            )
            .note("defaults are literals or constant expressions such as `-1` or `2 * 8`");
            return None;
        };
        if let Some(expected) = declared {
            if !expected.accepts(value.ty()) {
                self.err(
                    "E0305",
                    expr.span,
                    format!(
                        "the default for `${}` must be {expected}, found {}",
                        param.name.name,
                        value.ty()
                    ),
                );
                return None;
            }
        }
        Some(value)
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
        let name = name.strip_prefix("fabric::").unwrap_or(name);
        if let Some(native) = Native::lookup(name) {
            return Some(CallTarget::Native(native));
        }
        if self.out.functions.contains_key(name) {
            return Some(CallTarget::User(name.to_string()));
        }
        if let Some(info) = self.out.records.get(name) {
            if !info.is_enum() {
                return Some(CallTarget::Record(name.to_string()));
            }
        }
        let (owner, variant) = name.rsplit_once("::")?;
        let info = self.out.records.get(owner)?;
        let tag = info.variant_index(variant)?;
        Some(CallTarget::Variant(owner.to_string(), tag))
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
            match name {
                "ok" => return Some(CallTarget::Variant(crate::typedef::RESULT.to_string(), 0)),
                "fail" => return Some(CallTarget::Variant(crate::typedef::RESULT.to_string(), 1)),
                _ => {}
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
                    moved: Moved::No,
                    moved_span: None,
                },
            );
        }
        let unowned: HashSet<String> = def.params.iter().filter(|param| !param.owned).map(|param| param.name.name.clone()).collect();
        let saved_cx = std::mem::replace(
            &mut self.cx,
            Cx {
                in_function: true,
                ret_decl: def.ret.map(|t| t.ty),
                flow: Flow { vars, reachable: true },
                returns: Vec::new(),
                emit: Vec::new(),
                loans: Vec::new(),
                unowned,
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
            StmtKind::Emit { target, body } => {
                let target_ty = self.read_var(target);
                let explicitly_typed = self.lookup(&target.name).is_some_and(|found| found.state.declared == Some(target_ty));
                if !target_ty.is_emit_target() || !explicitly_typed {
                    self.err("E0601", target.span, format!("emit target `${}` must have an explicit io::Sink or brew::Frame capability type, found {target_ty}", target.name));
                }
                if self.cx.in_function && self.out.scopes.get(&target.id) != Some(&Scope::Local) {
                    self.err("E0607", target.span, "functions must receive their Sink capability as an explicit parameter; global capabilities are not ambient authority");
                }
                self.cx.emit.push(target_ty);
                self.block(body);
                self.cx.emit.pop();
            }
            StmtKind::Borrow { target, exclusive, body } => self.borrow_block(target, *exclusive, body),
            StmtKind::Match { subject, arms } => self.match_stmt(subject, arms),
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
            PartKind::Assign { target, ty, value, capability_binding } => {
                let value_ty = self.expr(value);
                if value_ty.is_capability() && matches!(&value.kind, ExprKind::Var(var) if !var.state) {
                    self.err("E0631", value.span, format!("{value_ty} capabilities are never copied"))
                        .suggest(value.span, format!("move {}", value), format!("write `move {}` to hand the capability over", value));
                }
                if *capability_binding && !value_ty.is_capability() {
                    self.err(
                        "E0606",
                        part.span,
                        format!("capability binding with `>>` requires a capability value (io::Sink, ink::Window or brew::Frame), found {value_ty}"),
                    );
                } else if !*capability_binding && value_ty.is_capability() {
                    self.err(
                        "E0606",
                        part.span,
                        format!("{value_ty} capabilities must be bound with `>>`, not ordinary `=`"),
                    );
                }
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
                self.err("E0605", part.span, "legacy `out` is forbidden; use `emit $sink { io::push($serialized) }`");
                for operand in operands { self.expr(operand); }
            }
            PartKind::Return { value } => self.return_stmt(part.span, value.as_ref()),
            PartKind::Borrow { target, acquire } => self.borrow(part.span, target, *acquire, lib),
            PartKind::SetField { target, path, value } => {
                let rhs = self.expr(value);
                self.set_field(target, path, rhs, value);
            }
            PartKind::Expr(expr) => match &expr.kind {
                ExprKind::Call { callee, args } => {
                    let ty = self.call(expr, callee, args, lib, true);
                    self.out.types.insert(expr.id, ty);
                }
                ExprKind::CallValue { .. } | ExprKind::Attempt(_) | ExprKind::Try(_) => {
                    self.expr(expr);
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
        if let Some(value) = value {
            if ty.is_capability() && matches!(&value.kind, ExprKind::Var(var) if !var.state) {
                self.err("E0631", value.span, format!("{ty} capabilities are never copied"))
                    .suggest(value.span, format!("move {}", value), format!("write `move {}` to hand the capability over", value));
            }
        }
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
                        moved: Moved::No,
                        moved_span: None,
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
            diagnostic.suggest(var.span, format!("${name}"), format!("a variable with a similar name exists: `${name}`"));
        }
    }

    fn require(&mut self, var: &VarRef) -> Option<Lookup> {
        match self.lookup(&var.name) {
            Some(found) => {
                self.out.scopes.insert(var.id, found.scope);
                if found.state.moved != Moved::No {
                    let certain = found.state.moved == Moved::Yes;
                    let message = if certain {
                        format!("use of moved value `${}`", var.name)
                    } else {
                        format!("`${}` may have been moved", var.name)
                    };
                    let diagnostic = self.err("E0630", var.span, message);
                    if let Some(origin) = found.state.moved_span {
                        diagnostic.label(origin, "value moved here");
                    }
                    diagnostic.note("assign a new value to the variable before using it again");
                }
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
            Some(found) => {
                if self.cx.in_function && found.scope == Scope::Global && found.state.ty.is_capability() {
                    self.err("E0610", var.span, format!("a function cannot read a global {} capability; receive it as an explicit typed parameter", found.state.ty));
                }
                found.state.ty
            },
            None => Ty::Any,
        }
    }

    fn loan_conflict(&mut self, var: &VarRef, action: &str, any_loan: bool) {
        let blocking = self
            .cx
            .loans
            .iter()
            .find(|loan| loan.name == var.name && (any_loan || !loan.exclusive))
            .cloned();
        let Some(loan) = blocking else { return };
        let code = if any_loan { "E0505" } else { "E0501" };
        let kind = if loan.exclusive { "exclusively" } else { "shared" };
        let diagnostic = self.err(code, var.span, format!("cannot {action} `${}` while it is borrowed ({kind})", var.name));
        diagnostic.label(loan.span, "borrowed here");
        diagnostic.note("the loan ends at the closing `}` of its `borrow` block");
    }

    fn check_not_borrowed(&mut self, var: &VarRef, found: &Lookup, action: &str) {
        self.loan_conflict(var, action, action == "release");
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
        if let Some(ann) = ann {
            self.check_ann(ann);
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
        self.cx.unowned.remove(&var.name);
        self.loan_conflict(var, "assign to", false);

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
                    moved: Moved::No,
                    moved_span: None,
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
        if (op.is_division() || op == BinOp::Div) && !matches!(found.state.ty, Ty::Vec(_)) {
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

    fn move_var(&mut self, var: &VarRef) -> Ty {
        if self.readonly(var, "move") {
            return Ty::Any;
        }
        let Some(found) = self.require(var) else { return Ty::Any };
        self.loan_conflict(var, "move", true);
        if found.state.borrow == Borrow::Yes {
            let diagnostic = self.err("E0505", var.span, format!("cannot move `${}` while it is borrowed", var.name));
            if let Some(origin) = found.state.borrow_span {
                diagnostic.label(origin, "borrowed here");
            }
        }
        if self.cx.in_function && (found.scope == Scope::Global || self.cx.unowned.contains(&var.name)) {
            self.err("E0633", var.span, format!("`${}` is not owned by this function and cannot be moved", var.name))
                .note("only `move` parameters and the function's own locals can be moved");
        }
        let span = var.span;
        self.update(&var.name, &found, |state| {
            state.moved = Moved::Yes;
            state.moved_span = Some(span);
        });
        found.state.ty
    }

    fn borrow_block(&mut self, target: &VarRef, exclusive: bool, body: &Block) {
        if self.readonly(target, "borrow") {
            self.block(body);
            return;
        }
        if let Some(found) = self.require(target) {
            let held: Vec<Loan> = self.cx.loans.iter().filter(|loan| loan.name == target.name).cloned().collect();
            let legacy = found.state.borrow == Borrow::Yes;
            let clash = if exclusive { held.first().cloned() } else { held.iter().find(|loan| loan.exclusive).cloned() };
            if clash.is_some() || (exclusive && legacy) {
                let wanted = if exclusive { "exclusively" } else { "as shared" };
                let diagnostic = self.err("E0504", target.span, format!("cannot borrow `${}` {wanted}: it is already borrowed", target.name));
                match clash {
                    Some(loan) => {
                        let kind = if loan.exclusive { "exclusive" } else { "shared" };
                        diagnostic.label(loan.span, format!("{kind} borrow starts here"));
                    }
                    None => {
                        if let Some(origin) = found.state.borrow_span {
                            diagnostic.label(origin, "borrowed here");
                        }
                    }
                }
                diagnostic.note("shared loans may overlap; an exclusive loan may not overlap any other loan");
            }
        }
        self.cx.loans.push(Loan { name: target.name.clone(), exclusive, span: target.span });
        self.block(body);
        self.cx.loans.pop();
    }

    fn check_ownership(&mut self, callee: &str, params: &[ParamInfo], args: &[Arg], slots: &[Slot]) {
        for (index, slot) in slots.iter().enumerate() {
            let Slot::Arg(position) = slot else { continue };
            let (Some(param), Some(arg)) = (params.get(index), args.get(*position)) else { continue };
            let moved = matches!(arg.value.kind, ExprKind::Move(_));
            let bare = matches!(&arg.value.kind, ExprKind::Var(var) if !var.state && var.name != "now");
            if param.owned && bare {
                self.err("E0632", arg.value.span, format!("`{callee}` takes ownership of `${}`", param.name))
                    .suggest(arg.value.span, format!("move {}", arg.value), format!("write `move {}` to hand the value over", arg.value));
            } else if !param.owned && moved {
                let plain = arg.value.to_string().trim_start_matches("move ").to_string();
                self.err("E0632", arg.value.span, format!("`{callee}` only borrows `${}`; remove `move`", param.name))
                    .suggest(arg.value.span, plain, "pass the variable without `move`")
                    .note("a parameter must be declared `move $name` to take ownership");
            }
        }
    }

    fn touches_of(&mut self, name: &str, seen: &mut HashSet<String>) -> Touch {
        let mut total = Touch::default();
        if !seen.insert(name.to_string()) {
            return total;
        }
        if self.silent == 0 && !self.in_progress.contains(name) {
            self.analyze_function(name);
        }
        let Some(&(def, _)) = self.defs.get(name) else { return total };
        let mut direct = Touch::default();
        let scopes = &self.out.scopes;
        let calls = &self.out.calls;
        let mut note = |var: &VarRef, write: bool| {
            if scopes.get(&var.id) == Some(&Scope::Global) && !var.state {
                if write {
                    direct.writes.insert(var.name.clone());
                } else {
                    direct.reads.insert(var.name.clone());
                }
            }
        };
        walk_block(&def.body, &mut |stmt| {
            let mut exprs: Vec<&Expr> = Vec::new();
            match &stmt.kind {
                StmtKind::Line(line) => {
                    for part in &line.parts {
                        match &part.kind {
                            PartKind::Assign { target, .. } | PartKind::Compound { target, .. } | PartKind::IncDec { target, .. } => note(target, true),
                            PartKind::Borrow { target, .. } | PartKind::SetField { target, .. } => note(target, true),
                            _ => {}
                        }
                        exprs.extend(part_exprs(part));
                    }
                }
                StmtKind::If { cond, .. } | StmtKind::While { cond, .. } => exprs.push(cond),
                StmtKind::Match { subject, .. } => exprs.push(subject),
                StmtKind::Emit { target, .. } | StmtKind::Borrow { target, .. } => note(target, false),
            }
            for expr in exprs {
                walk_expr(expr, &mut |node| match &node.kind {
                    ExprKind::Var(var) => note(var, false),
                    ExprKind::Move(var) => note(var, true),
                    ExprKind::IncDec { target, .. } => note(target, true),
                    ExprKind::Lambda { captures, .. } => captures.iter().for_each(|var| note(var, false)),
                    ExprKind::Call { .. } => {
                        if let Some(CallTarget::User(callee)) = calls.get(&node.id) {
                            direct.calls.insert(callee.clone());
                        }
                    }
                    _ => {}
                });
            }
        });
        let callees: Vec<String> = direct.calls.iter().cloned().collect();
        total.reads.extend(direct.reads);
        total.writes.extend(direct.writes);
        for callee in callees {
            let inner = self.touches_of(&callee, seen);
            total.reads.extend(inner.reads);
            total.writes.extend(inner.writes);
        }
        total
    }

    fn check_call_loans(&mut self, name: &str, span: Span, spawn: bool) {
        if self.cx.loans.is_empty() || self.silent > 0 {
            return;
        }
        let touch = self.touches_of(name, &mut HashSet::new());
        let loans = self.cx.loans.clone();
        for loan in loans {
            let writes = touch.writes.contains(&loan.name);
            let reads = touch.reads.contains(&loan.name);
            let conflict = if spawn { writes || (loan.exclusive && reads) } else { !loan.exclusive && writes };
            if !conflict {
                continue;
            }
            let how = if writes { "writes" } else { "reads" };
            let kind = if loan.exclusive { "exclusively" } else { "shared" };
            let what = if spawn { "task" } else { "call" };
            self.err("E0506", span, format!("this {what} of `{name}` {how} `${}`, which is borrowed ({kind})", loan.name))
                .label(loan.span, "borrowed here");
        }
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
            ExprKind::Move(var) => self.move_var(var),
            ExprKind::Group(inner) => self.expr(inner),
            ExprKind::IncDec { target, delta, .. } => self.incdec(target, *delta),
            ExprKind::Unary { op, operand } => {
                let ty = self.expr(operand);
                match op {
                    UnOp::Neg => {
                        if let Ty::Vec(kind) = ty {
                            return Ty::Vec(kind);
                        }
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
            ExprKind::Field { base, name } => {
                let ty = self.expr(base);
                self.field_type(ty, name)
            }
            ExprKind::CallValue { callee, args } => {
                let target = self.expr(callee);
                for arg in args {
                    let ty = self.expr(&arg.value);
                    if ty.is_capability() && !matches!(&arg.value.kind, ExprKind::Move(_)) {
                        self.err("E0631", arg.value.span, format!("{ty} capabilities are never copied"));
                    }
                }
                if !matches!(target, Ty::Func | Ty::Any) {
                    self.err("E0425", callee.span, format!("{target} is not a function value and cannot be called"));
                }
                self.havoc();
                Ty::Any
            }
            ExprKind::FuncRef(path) => {
                match self.resolve_callee(path) {
                    Some(target @ CallTarget::User(_)) => {
                        self.out.calls.insert(expr.id, target);
                    }
                    Some(_) => {
                        self.err("E0426", path.span, format!("`{}` is not a user function and cannot be used as a value", path.joined()));
                    }
                    None => {
                        let name = path.joined();
                        let names = self.callable_names();
                        let suggestion = closest(&name, names.iter().map(String::as_str)).map(str::to_string);
                        let diagnostic = self.err("E0402", path.span, format!("cannot find function `{name}`"));
                        if let Some(found) = suggestion {
                            diagnostic.suggest(path.span, found.clone(), format!("a function with a similar name exists: `{found}`"));
                        }
                    }
                }
                Ty::Func
            }
            ExprKind::Lambda { captures, .. } => {
                for var in captures {
                    let ty = self.read_var(var);
                    if ty.is_capability() {
                        self.err("E0440", var.span, format!("a function value cannot capture the {ty} capability `${}`", var.name))
                            .note("pass capabilities as explicit parameters instead");
                    }
                }
                Ty::Func
            }
            ExprKind::Attempt(inner) => {
                self.expr(inner);
                result_ty()
            }
            ExprKind::Try(inner) => {
                let ty = self.expr(inner);
                if !matches!(ty, Ty::Any) && ty != result_ty() {
                    self.err("E0427", inner.span, format!("`try` needs a result, found {ty}"))
                        .note("wrap a failing call with `attempt` to get a result");
                }
                if self.cx.in_function {
                    match self.cx.ret_decl {
                        Some(declared) if !declared.accepts(result_ty()) => {
                            self.err("E0428", expr.span, format!("`try` can return a failure, but this function is declared to return $[{declared}]"))
                                .note("declare the function `$[result]` or leave its return type unannotated");
                        }
                        _ => {}
                    }
                    self.cx.returns.push(result_ty());
                }
                Ty::Any
            }
        }
    }

    fn field_type(&mut self, base: Ty, name: &Ident) -> Ty {
        match base {
            Ty::Any => Ty::Any,
            Ty::User(id) => {
                let owner = user_type_name(id);
                let Some(info) = self.out.records.get(&owner).cloned() else { return Ty::Any };
                if info.is_enum() {
                    self.err("E0424", name.span, format!("`{owner}` is an enum; read its payload with `match`"));
                    return Ty::Any;
                }
                match info.fields().iter().find(|field| &*field.name == name.name.as_str()) {
                    Some(field) => field.ty.unwrap_or(Ty::Any),
                    None => {
                        let names: Vec<&str> = info.fields().iter().map(|field| &*field.name).collect();
                        let suggestion = closest(&name.name, names.iter().copied()).map(str::to_string);
                        let diagnostic = self.err("E0421", name.span, format!("`{owner}` has no field `{}`", name.name));
                        match suggestion {
                            Some(found) => diagnostic.suggest(name.span, found.clone(), format!("a field with a similar name exists: `{found}`")),
                            None => diagnostic.note(format!("fields: {}", names.join(", "))),
                        };
                        Ty::Any
                    }
                }
            }
            other => {
                self.err("E0421", name.span, format!("{other} has no field `{}`", name.name));
                Ty::Any
            }
        }
    }

    fn set_field(&mut self, target: &VarRef, path: &[Ident], rhs: Ty, value: &Expr) {
        if self.readonly(target, "modify") {
            return;
        }
        let Some(found) = self.require(target) else { return };
        self.check_not_borrowed(target, &found, "mutate");
        let mut ty = found.state.ty;
        for name in path {
            ty = self.field_type(ty, name);
        }
        if !ty.accepts(rhs) {
            let last = path.last().map(|name| name.name.as_str()).unwrap_or("");
            self.err("E0302", value.span, format!("field `{last}` is {ty}, it cannot hold {rhs}"));
        }
    }

    fn match_stmt(&mut self, subject: &Expr, arms: &[MatchArm]) {
        let subject_ty = self.expr(subject);
        let before = self.cx.flow.clone();
        let mut joined: Option<Flow> = None;
        let mut catch_all = false;
        let mut owner: Option<Rc<TypeInfo>> = None;
        let mut covered: HashSet<usize> = HashSet::new();
        for arm in arms {
            self.cx.flow = before.clone();
            match &arm.pattern.kind {
                PatKind::Wild => catch_all = true,
                PatKind::Bind(var) => {
                    catch_all = true;
                    self.assign(var, None, subject_ty);
                }
                PatKind::Literal(expr) => {
                    let ty = self.expr(expr);
                    if !subject_ty.accepts(ty) || matches!(subject_ty, Ty::User(_)) {
                        self.err("E0429", arm.pattern.span, format!("cannot match {subject_ty} against {ty}"));
                    }
                }
                PatKind::Variant { path, binds } => {
                    let target = self.resolve_callee(path);
                    match target {
                        Some(CallTarget::Variant(name, tag)) => {
                            self.out.calls.insert(arm.pattern.id, CallTarget::Variant(name.clone(), tag));
                            let info = self.out.records.get(&name).cloned().unwrap();
                            if !subject_ty.accepts(info.ty()) {
                                self.err("E0429", arm.pattern.span, format!("cannot match {subject_ty} against `{}`", path.joined()));
                            }
                            let fields: Vec<Field> = info.variants()[tag].fields.clone();
                            if !binds.is_empty() && binds.len() != fields.len() {
                                self.err("E0401", arm.pattern.span, format!("`{}` carries {} value(s), the pattern names {}", path.joined(), fields.len(), binds.len()));
                            }
                            for (index, bind) in binds.iter().enumerate() {
                                if let Some(var) = bind {
                                    let ty = fields.get(index).and_then(|field| field.ty).unwrap_or(Ty::Any);
                                    self.assign(var, None, ty);
                                }
                            }
                            if !covered.insert(tag) {
                                self.warn("W0207", arm.pattern.span, "this variant was already matched by an earlier arm");
                            }
                            owner = Some(info);
                        }
                        _ => {
                            self.err("E0429", arm.pattern.span, format!("`{}` is not an enum variant", path.joined()));
                        }
                    }
                }
            }
            self.block(&arm.body);
            let after = self.cx.flow.clone();
            joined = Some(match joined {
                Some(previous) => join_flow(previous, after),
                None => after,
            });
        }
        let exhaustive = catch_all
            || owner.as_ref().is_some_and(|info| (0..info.variants().len()).all(|tag| covered.contains(&tag)));
        if !exhaustive {
            if let Some(info) = &owner {
                let missing: Vec<String> = info
                    .variants()
                    .iter()
                    .enumerate()
                    .filter(|(tag, _)| !covered.contains(tag))
                    .map(|(_, variant)| format!("`{}::{}`", info.name, variant.name))
                    .collect();
                self.err("E0430", subject.span, format!("this `match` does not cover {}", missing.join(", ")))
                    .note("add the missing arms or a final `_ :: { ... }` arm");
            }
        }
        self.cx.flow = match joined {
            Some(flow) if exhaustive => flow,
            Some(flow) => join_flow(flow, before),
            None => before,
        };
    }

    fn binary(&mut self, expr: &Expr, op: BinOp, a: Ty, b: Ty, rhs: &Expr) -> Ty {
        if op.is_division() && !matches!(a, Ty::Vec(_)) {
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

    fn reject_labels(&mut self, name: &str, args: &[Arg]) -> bool {
        let mut clean = true;
        for arg in args {
            if let Some(label) = &arg.label {
                clean = false;
                self.err(
                    "E0415",
                    arg.span,
                    format!("`{name}` does not accept labeled arguments, found `->{}`", label.name),
                );
            }
        }
        clean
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

    fn check_args(&mut self, name: &str, params: &[Option<Ty>], args: &[Arg], tys: &[Ty]) {
        for (index, ((param, arg), actual)) in params.iter().zip(args).zip(tys).enumerate() {
            if let Some(expected) = param {
                if !expected.accepts(*actual) {
                    self.err(
                        "E0305",
                        arg.value.span,
                        format!(
                            "argument {} of `{name}` must be {expected}, found {actual}",
                            index + 1
                        ),
                    );
                }
            }
        }
    }

    fn bind_args(&mut self, name: &str, span: Span, params: &[ParamInfo], args: &[Arg], tys: &[Ty]) -> Option<Vec<Slot>> {
        let labeled = args.iter().any(|arg| arg.label.is_some());
        let required = params.iter().filter(|param| param.default.is_none()).count();
        let positional = args.iter().take_while(|arg| arg.label.is_none()).count();
        if positional > params.len() || (!labeled && args.len() < required) {
            let expected = if required == params.len() {
                format!("{required}")
            } else {
                format!("{required} to {}", params.len())
            };
            self.err("E0401", span, format!("`{name}` takes {expected} argument(s), got {}", args.len()));
            return None;
        }

        let mut ok = true;
        let mut bound: Vec<Option<usize>> = vec![None; params.len()];
        for index in 0..positional {
            bound[index] = Some(index);
            if params[index].label_only {
                ok = false;
                let label = &params[index].name;
                self.err(
                    "E0412",
                    args[index].span,
                    format!("`{name}` takes `{label}` as a labeled argument"),
                )
                .note(format!("write `->{label}:value`"));
            }
        }
        for (index, arg) in args.iter().enumerate().skip(positional) {
            let Some(label) = &arg.label else { continue };
            match params.iter().position(|param| param.name == label.name) {
                None => {
                    ok = false;
                    let names: Vec<&str> = params.iter().map(|param| param.name.as_str()).collect();
                    let suggestion = closest(&label.name, names.iter().copied()).map(str::to_string);
                    let diagnostic = self.err(
                        "E0409",
                        label.span,
                        format!("`{name}` has no parameter labeled `{}`", label.name),
                    );
                    match suggestion {
                        Some(found) => diagnostic.suggest(label.span, found.clone(), format!("a parameter with a similar name exists: `->{found}`")),
                        None if names.is_empty() => diagnostic.note("this function takes no parameters"),
                        None => diagnostic.note(format!(
                            "valid labels: {}",
                            names.iter().map(|n| format!("`->{n}`")).collect::<Vec<_>>().join(", ")
                        )),
                    };
                }
                Some(slot) => match bound[slot] {
                    Some(first) => {
                        ok = false;
                        let diagnostic = self.err(
                            "E0410",
                            arg.span,
                            format!("argument `{}` of `{name}` is given more than once", label.name),
                        );
                        diagnostic.label(args[first].span, "first given here");
                    }
                    None => bound[slot] = Some(index),
                },
            }
        }
        for (slot, param) in params.iter().enumerate() {
            if bound[slot].is_none() && param.default.is_none() {
                ok = false;
                self.err(
                    "E0411",
                    span,
                    format!("missing required argument `->{}` in call to `{name}`", param.name),
                );
            }
        }
        for (slot, param) in params.iter().enumerate() {
            let (Some(index), Some(expected)) = (bound[slot], param.ty) else { continue };
            if !expected.accepts(tys[index]) {
                ok = false;
                let which = match &args[index].label {
                    Some(label) => format!("`->{}`", label.name),
                    None => format!("{}", index + 1),
                };
                self.err(
                    "E0305",
                    args[index].value.span,
                    format!("argument {which} of `{name}` must be {expected}, found {}", tys[index]),
                );
            }
        }
        if !ok {
            return None;
        }
        Some(
            bound
                .iter()
                .zip(params)
                .map(|(slot, param)| match slot {
                    Some(index) => Slot::Arg(*index),
                    None => Slot::Default(param.default.clone().unwrap_or(Value::Nil)),
                })
                .collect(),
        )
    }

    fn call(
        &mut self,
        expr: &Expr,
        callee: &Path,
        args: &[Arg],
        lib: Option<LibKind>,
        stmt: bool,
    ) -> Ty {
        let tys: Vec<Ty> = args.iter().map(|arg| self.expr(&arg.value)).collect();
        let canonical = callee.joined();
        if canonical == "io::push" {
            self.reject_labels("io::push", args);
            if !self.cx.emit.contains(&Ty::Sink) {
                self.err("E0602", expr.span, "`io::push` is only permitted inside an explicit `emit $sink { ... }` block");
            }
            if !stmt {
                self.err("E0606", expr.span, "`io::push` must be a standalone statement, not an expression");
            }
            if args.len() != 1 {
                self.err("E0603", expr.span, "`io::push` takes exactly one explicitly serialized value");
            } else if !matches!(tys[0], Ty::Str | Ty::Any) {
                self.err("E0604", args[0].value.span, format!("`io::push` requires a string; implicit coercion from {} is forbidden", tys[0]));
            }
            self.out.calls.insert(expr.id, CallTarget::Push);
            return Ty::Nil;
        }
        let Some(target) = self.resolve_callee(callee) else {
            let name = callee.joined();
            let names = self.callable_names();
            let suggestion = closest(&name, names.iter().map(String::as_str)).map(str::to_string);
            let diagnostic = self.err("E0402", callee.span, format!("cannot find function `{name}`"));
            if let Some(found) = suggestion {
                diagnostic.suggest(callee.span, found.clone(), format!("a function with a similar name exists: `{found}`"));
            }
            return Ty::Any;
        };
        self.out.calls.insert(expr.id, target.clone());

        match target {
            CallTarget::Push => Ty::Nil,
            CallTarget::Yield => {
                self.need_statement_lib(expr.span, "yield", LibKind::Sync, lib, stmt);
                if !self.cx.in_function {
                    self.err("E0510", expr.span, "yield is only allowed inside def");
                }
                if self.reject_labels("yield", args) && self.check_arity(expr.span, "yield", 1, args.len()) {
                    self.check_args("yield", &[Some(Ty::Num)], args, &tys);
                }
                Ty::Nil
            }
            CallTarget::Dispatch => {
                self.need_statement_lib(expr.span, "dispatch", LibKind::Sched, lib, stmt);
                if self.cx.in_function {
                    self.err("E0511", expr.span, "dispatch is only allowed outside def");
                }
                if self.reject_labels("dispatch", args) {
                    if args.len() > 1 {
                        self.err("E0401", expr.span, "`dispatch` takes at most one time limit");
                    } else {
                        self.check_args("dispatch", &[Some(Ty::Num)], args, &tys);
                    }
                }
                self.havoc();
                Ty::Nil
            }
            CallTarget::Release => {
                self.need_statement_lib(expr.span, "release", LibKind::Drop, lib, stmt);
                self.reject_labels("release", args);
                match args {
                    [Arg { label: None, value: Expr { kind: ExprKind::Var(var), .. }, .. }] if !var.state => {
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
                if let Some(slots) = self.bind_args(&name, expr.span, &info.params, args, &tys) {
                    self.check_ownership(&name, &info.params, args, &slots);
                    self.out.bindings.insert(expr.id, slots);
                }
                self.check_call_loans(&name, expr.span, spawn);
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
            CallTarget::Record(name) => {
                let info = self.out.records.get(&name).cloned().unwrap();
                self.construct(expr, &name, info.ty(), info.fields(), args, &tys)
            }
            CallTarget::Variant(owner, tag) => {
                let info = self.out.records.get(&owner).cloned().unwrap();
                let variant = &info.variants()[tag];
                let name = format!("{owner}::{}", variant.name);
                self.construct(expr, &name, info.ty(), &variant.fields, args, &tys)
            }
            CallTarget::Native(native) => {
                if native.name() == "io::stdout" && self.cx.in_function {
                    self.err("E0609", expr.span, "io::stdout() may only be acquired at the program boundary; pass the Sink capability into functions");
                }
                if native.kind() == Kind::Frame && !self.cx.emit.contains(&Ty::Frame) {
                    self.err(
                        "E0611",
                        expr.span,
                        format!("`{}` is only permitted inside an explicit `emit $frame {{ ... }}` block", native.name()),
                    );
                }
                if native.kind() == Kind::Scheduler {
                    if self.cx.in_function {
                        self.err("E0511", expr.span, format!("`{}` advances the scheduler and is only allowed outside def", native.name()));
                    }
                    self.havoc();
                }
                if stmt && lib == Some(LibKind::Task) {
                    self.err(
                        "E0405",
                        expr.span,
                        format!("`{}` is a native function and cannot be started as a task", native.name()),
                    );
                }
                let sig = native.sig();
                let params: Vec<ParamInfo> = sig
                    .params
                    .iter()
                    .map(|param| ParamInfo {
                        name: param.name.to_string(),
                        ty: Some(param.ty),
                        default: param.default.map(|d| d.value()),
                        label_only: param.label_only,
                        owned: param.owned,
                    })
                    .collect();
                if matches!(native.name(), "bridge::open" | "fs::open") && self.cx.in_function {
                    self.err(
                        "E0622",
                        expr.span,
                        format!("{}() may only be called at the program boundary; pass the capability into functions", native.name()),
                    );
                }
                if sig.rest {
                    return self.variadic_native(expr, native, &params, args, &tys);
                }
                let mut ret = sig.ret;
                if let Some(slots) = self.bind_args(native.name(), expr.span, &params, args, &tys) {
                    self.check_ownership(native.name(), &params, args, &slots);
                    if ret == Ty::Any && native.name().starts_with("simd::") {
                        let shaped = if native.name() == "simd::select" { 1 } else { 0 };
                        if let Some(Slot::Arg(index)) = slots.get(shaped) {
                            if let Ty::Vec(_) = tys[*index] {
                                ret = tys[*index];
                            }
                        }
                    }
                    self.out.bindings.insert(expr.id, slots);
                }
                ret
            }
        }
    }

    fn construct(&mut self, expr: &Expr, name: &str, ty: Ty, fields: &[Field], args: &[Arg], tys: &[Ty]) -> Ty {
        let params: Vec<ParamInfo> = fields
            .iter()
            .map(|field| ParamInfo { name: field.name.to_string(), ty: field.ty, default: field.default.clone(), label_only: false, owned: false })
            .collect();
        if let Some(slots) = self.bind_args(name, expr.span, &params, args, tys) {
            self.out.bindings.insert(expr.id, slots);
        }
        for (arg, arg_ty) in args.iter().zip(tys) {
            if arg_ty.is_capability() {
                self.err("E0441", arg.value.span, format!("a {arg_ty} capability cannot be stored in `{name}`"));
            }
        }
        ty
    }

    fn variadic_native(&mut self, expr: &Expr, native: Native, params: &[ParamInfo], args: &[Arg], tys: &[Ty]) -> Ty {
        let name = native.name();
        let fixed = params.len();
        let split = fixed.min(args.len());
        let mut ok = self.reject_labels(name, &args[split..]);
        let Some(mut slots) = self.bind_args(name, expr.span, params, &args[..split], &tys[..split]) else {
            return native.sig().ret;
        };
        for (offset, ty) in tys.iter().enumerate().skip(split) {
            let shareable = (name == "strand::spawn" && matches!(ty, Ty::Handle(_)) && !ty.is_capability())
                || (name == "bridge::call" && *ty == Ty::Handle(crate::types::HKind::Block));
            if !shareable && !matches!(ty, Ty::Num | Ty::Bool | Ty::Str | Ty::Any) {
                ok = false;
                let wanted = if name == "strand::spawn" {
                    "a number, bool, string, sink or shareable handle (strand::Mutex, strand::Atomic, strand::Channel)"
                } else {
                    "a number, bool or string"
                };
                self.err(
                    "E0305",
                    args[offset].value.span,
                    format!("argument {} of `{name}` must be {wanted}, found {ty}", offset + 1),
                );
            }
            slots.push(Slot::Arg(offset));
        }
        let mut ret = native.sig().ret;
        let signature_arg = if name == "bridge::call" { args.get(1) } else { None };
        if let Some(Arg { value: Expr { kind: ExprKind::Str(text), .. }, span, .. }) = signature_arg {
            match crate::signature::parse(text) {
                Err(message) => {
                    ok = false;
                    self.err("E0620", *span, format!("invalid FFI signature: {message}"))
                        .note("a signature is written `symbol(type, ...) -> type`, for example `add(i32, i32) -> i32`");
                }
                Ok(signature) => {
                    let extra = args.len().saturating_sub(fixed);
                    let wanted = signature.arg_types();
                    if ok && extra != wanted.len() {
                        ok = false;
                        let detail = if signature.returns_record() { " (the first is the block that receives the returned struct)" } else { "" };
                        self.err(
                            "E0621",
                            expr.span,
                            format!("`{}` takes {} argument(s){detail}, the call passes {extra}", signature.name, wanted.len()),
                        );
                    } else if ok {
                        for (index, ctype) in wanted.iter().enumerate() {
                            let position = fixed + index;
                            if !ctype.accepts(tys[position]) {
                                ok = false;
                                self.err(
                                    "E0305",
                                    args[position].value.span,
                                    format!(
                                        "argument {} of `{}` must be {} ({ctype}), found {}",
                                        index + 1,
                                        signature.name,
                                        ctype.ty(),
                                        tys[position]
                                    ),
                                );
                            }
                        }
                    }
                    ret = signature.ret_ty();
                }
            }
        }
        if ok {
            self.out.bindings.insert(expr.id, slots);
        }
        ret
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

#[cfg(test)]
mod capability_binding_tests {
    use super::*;
    use crate::parser::parse_module;

    fn analyze_source(source: &str) -> Diagnostics {
        let mut diagnostics = Diagnostics::new();
        let module = parse_module(0, "capability_binding_test", source, &mut diagnostics);
        let _ = analyze(&[module], None, &mut diagnostics);
        diagnostics
    }

    #[test]
    fn sink_capability_requires_and_accepts_binding_operator() {
        let diagnostics = analyze_source(
            "$stdout $[io::Stdout] >> io::stdout()\n",
        );
        assert!(!diagnostics.has_errors(), "{:#?}", diagnostics.items());
    }

    #[test]
    fn sink_value_cannot_use_ordinary_assignment() {
        let diagnostics = analyze_source("$stdout = io::stdout()\n");
        assert!(diagnostics.has_errors());
        assert!(diagnostics.items().iter().any(|item| item.code == "E0606"));
    }

    #[test]
    fn non_sink_value_cannot_use_capability_binding() {
        let diagnostics = analyze_source("$not_a_sink $[io::Sink] >> \"hello\"\n");
        assert!(diagnostics.has_errors());
        assert!(diagnostics.items().iter().any(|item| item.code == "E0606"));
    }
}
