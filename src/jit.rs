use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{self, types, AbiParam, BlockArg, InstBuilder, MemFlagsData, Signature, StackSlotData, StackSlotKind};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, FuncId, Linkage, Module};

use crate::bytecode::{Function, Keep, Name, Op};
use crate::simd::Lanes;
use crate::host::raw::Raw;
use crate::types::{BinOp, HKind, Scope, Ty, VKind};
use crate::jitrt::{self, Heap, Host, Site, Tables};
use crate::value::Value;
use crate::vm::Table;

#[path = "freestanding.rs"]
pub mod freestanding;

const FAULT_DIVISION: u32 = 1;
const FAULT_RECURSION: u32 = 2;
const FAULT_ACCESS: u32 = 3;
const FAULT_RANGE: u32 = 4;
const FAULT_PLAIN: u32 = 5;
const FAULT_EXACT: u32 = 6;
pub const FAULT_MESSAGE: u32 = 7;
const EXACT_LIMIT: f64 = 9_007_199_254_740_992.0;
const SITE_OFFSET: i32 = 12;
const A_OFFSET: i32 = 16;
const B_OFFSET: i32 = 24;
const TRACE_LEN_OFFSET: i32 = 32;
const TRACE_OFFSET: i32 = 40;
const TRACE_CAP: i64 = 32;
const TYPE_NAMES: [&str; 10] = ["u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64", "f32", "f64"];
const SITE_LOAD_F32X4: u32 = 10;
const SITE_LOAD_I32X4: u32 = 11;
const SITE_STORE_VECTOR: u32 = 12;
const SITE_CLAMP: u32 = 13;
const SITE_SMOOTHSTEP: u32 = 14;
const SITE_LOAD_F32X8: u32 = 15;
const SITE_STORE_VECTOR8: u32 = 16;
const SITE_MISALIGNED: u32 = 17;
const DEPTH_CAP: usize = 50_000;
const FAULT_OFFSET: i32 = 0;
const DEPTH_OFFSET: i32 = 4;
const LIMIT_OFFSET: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum T {
    Num,
    Bool,
    F32x4,
    I32x4,
    F32x8,
    Block,
    Text,
    Unit,
    Val,
}

impl T {
    fn from_ty(ty: Option<Ty>) -> Option<T> {
        match ty {
            Some(Ty::Num) => Some(T::Num),
            Some(Ty::Bool) => Some(T::Bool),
            Some(Ty::Vec(VKind::F32x4)) => Some(T::F32x4),
            Some(Ty::Vec(VKind::I32x4)) => Some(T::I32x4),
            Some(Ty::Vec(VKind::F32x8)) => Some(T::F32x8),
            Some(Ty::Handle(HKind::Block)) => Some(T::Block),
            Some(Ty::Nil) => Some(T::Unit),
            _ => None,
        }
    }

    fn clif(self) -> ir::Type {
        match self {
            T::Num => types::F64,
            T::Bool => types::I8,
            T::F32x4 => types::F32X4,
            T::I32x4 => types::I32X4,
            T::Block | T::F32x8 | T::Val => types::I64,
            T::Text | T::Unit => types::I8,
        }
    }

    fn name(self) -> &'static str {
        match self {
            T::Num => "number",
            T::Bool => "bool",
            T::F32x4 => "f32x4",
            T::I32x4 => "i32x4",
            T::F32x8 => "f32x8",
            T::Block => "raw::Block",
            T::Text => "text",
            T::Unit => "nothing",
            T::Val => "value",
        }
    }

    fn is_vector(self) -> bool {
        matches!(self, T::F32x4 | T::I32x4)
    }

    fn boxable(self) -> bool {
        self != T::Block
    }

    fn scalar(self) -> bool {
        matches!(self, T::Num | T::Bool | T::F32x4 | T::I32x4 | T::F32x8)
    }
}

fn param_type(ty: Option<Ty>) -> T {
    match T::from_ty(ty) {
        Some(T::Unit) | None => T::Val,
        Some(other) => other,
    }
}

fn declared_type(ty: Option<Ty>) -> Option<T> {
    match ty {
        Some(Ty::Num) => Some(T::Num),
        Some(Ty::Bool) => Some(T::Bool),
        Some(Ty::Vec(VKind::F32x4)) => Some(T::F32x4),
        Some(Ty::Vec(VKind::I32x4)) => Some(T::I32x4),
        Some(Ty::Vec(VKind::F32x8)) => Some(T::F32x8),
        _ => None,
    }
}

#[derive(Clone)]
pub(crate) struct Sig {
    params: Vec<T>,
    declared: Vec<Option<Ty>>,
    ret: T,
    ret_declared: Option<Ty>,
    external: Option<Name>,
    abi: Option<Rc<Abi>>,
    indirect: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CType {
    Ptr,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    Bool,
}

pub(crate) struct Abi {
    params: Vec<CType>,
    ret: Option<CType>,
}

impl CType {
    fn parse(text: &str) -> Option<CType> {
        Some(match text {
            "ptr" => CType::Ptr,
            "i8" => CType::I8,
            "u8" => CType::U8,
            "i16" => CType::I16,
            "u16" => CType::U16,
            "i32" => CType::I32,
            "u32" => CType::U32,
            "i64" => CType::I64,
            "u64" => CType::U64,
            "f32" => CType::F32,
            "f64" => CType::F64,
            "bool" => CType::Bool,
            _ => return None,
        })
    }

    fn clif(self) -> ir::Type {
        match self {
            CType::Bool | CType::I8 | CType::U8 => types::I8,
            CType::I16 | CType::U16 => types::I16,
            CType::I32 | CType::U32 => types::I32,
            CType::Ptr | CType::I64 | CType::U64 => types::I64,
            CType::F32 => types::F32,
            CType::F64 => types::F64,
        }
    }

    fn param(self) -> AbiParam {
        match self {
            CType::I8 | CType::I16 => AbiParam::new(self.clif()).sext(),
            CType::Bool | CType::U8 | CType::U16 => AbiParam::new(self.clif()).uext(),
            _ => AbiParam::new(self.clif()),
        }
    }

    fn accepts(self, ty: T) -> bool {
        match self {
            CType::Bool => ty == T::Bool,
            CType::Ptr => matches!(ty, T::Num | T::Block),
            _ => ty == T::Num,
        }
    }
}

fn abi_of(text: &str, params: &[T], ret: T) -> Result<Abi, String> {
    let (inputs, output) = text.split_once("->").unwrap_or((text, ""));
    let code = |word: &str| CType::parse(word.trim()).ok_or_else(|| format!("`@abi` does not know the type `{}`", word.trim()));
    let types = inputs.split(',').filter(|word| !word.trim().is_empty()).map(code).collect::<Result<Vec<_>, _>>()?;
    if types.len() != params.len() {
        return Err(format!("`@abi` names {} parameter type(s) for {} parameter(s)", types.len(), params.len()));
    }
    if let Some((index, _)) = types.iter().zip(params).enumerate().find(|(_, (kind, ty))| !kind.accepts(**ty)) {
        return Err(format!("`@abi` parameter {} does not match the declared Fabric type", index + 1));
    }
    let result = match output.trim() {
        "" => None,
        word => Some(code(word)?),
    };
    match (result, ret) {
        (None, _) => {}
        (Some(kind), ty) if kind.accepts(ty) && ty != T::Block => {}
        _ => return Err("the `@abi` result does not match the declared Fabric result".into()),
    }
    Ok(Abi { params: types, ret: result })
}

impl Sig {
    fn c_param(&self, index: usize) -> Option<CType> {
        let skip = usize::from(self.indirect);
        if let Some(abi) = &self.abi {
            return abi.params.get(index - skip).copied();
        }
        match self.params[index] {
            T::Num => Some(CType::F64),
            T::Bool => Some(CType::Bool),
            T::Block => Some(CType::Ptr),
            _ => None,
        }
    }

    fn c_return(&self) -> Option<CType> {
        if let Some(kind) = self.abi.as_ref().and_then(|abi| abi.ret) {
            return Some(kind);
        }
        match self.ret {
            T::Num => Some(CType::F64),
            T::Bool => Some(CType::Bool),
            T::Block => Some(CType::Ptr),
            _ => None,
        }
    }
}

pub(crate) fn c_signature(module: &impl Module, sig: &Sig) -> Signature {
    let mut signature = module.make_signature();
    for index in usize::from(sig.indirect)..sig.params.len() {
        signature.params.push(match sig.c_param(index) {
            Some(kind) => kind.param(),
            None => AbiParam::new(sig.params[index].clif()),
        });
    }
    if let Some(kind) = sig.c_return() {
        signature.returns.push(kind.param());
    }
    signature
}

pub(crate) fn to_c(b: &mut FunctionBuilder, value: ir::Value, given: T, kind: Option<CType>) -> ir::Value {
    let Some(kind) = kind else { return value };
    if given == T::Block {
        return b.ins().load(types::I64, MemFlagsData::trusted(), value, 0);
    }
    match kind {
        CType::Bool | CType::F64 => value,
        CType::F32 => b.ins().fdemote(types::F32, value),
        CType::Ptr | CType::U64 => b.ins().fcvt_to_uint_sat(types::I64, value),
        CType::I64 => b.ins().fcvt_to_sint_sat(types::I64, value),
        _ => {
            let wide = b.ins().fcvt_to_sint_sat(types::I64, value);
            b.ins().ireduce(kind.clif(), wide)
        }
    }
}

pub(crate) fn from_c(b: &mut FunctionBuilder, value: ir::Value, kind: Option<CType>) -> ir::Value {
    let Some(kind) = kind else { return value };
    match kind {
        CType::Bool | CType::F64 => value,
        CType::F32 => b.ins().fpromote(types::F64, value),
        CType::I64 => b.ins().fcvt_from_sint(types::F64, value),
        CType::Ptr | CType::U64 => b.ins().fcvt_from_uint(types::F64, value),
        CType::I8 | CType::I16 | CType::I32 => {
            let wide = b.ins().sextend(types::I64, value);
            b.ins().fcvt_from_sint(types::F64, wide)
        }
        CType::U8 | CType::U16 | CType::U32 => {
            let wide = b.ins().uextend(types::I64, value);
            b.ins().fcvt_from_sint(types::F64, wide)
        }
    }
}

const WIDEN_RETURN: &str = "\u{0}widen";

fn signature_of(function: &Function) -> Option<Sig> {
    if function.yields {
        return None;
    }
    let params: Vec<T> = function.params.iter().map(|param| param_type(param.ty)).collect();
    let declared: Vec<Option<Ty>> = function.params.iter().map(|param| param.ty).collect();
    let ret = match function.ret {
        None | Some(Ty::Nil) => T::Unit,
        Some(Ty::Handle(HKind::Block)) => T::Val,
        declared => T::from_ty(declared).unwrap_or(T::Val),
    };
    Some(Sig { params, declared, ret, ret_declared: function.ret, external: None, abi: None, indirect: false })
}

#[derive(Clone, PartialEq)]
struct State {
    stack: Vec<T>,
    consts: Vec<Option<f64>>,
    texts: Vec<Option<Rc<str>>>,
    defined: u64,
    handlers: Vec<usize>,
}

pub(crate) struct Plan {
    vars: Vec<(Name, T)>,
    declared: Vec<Option<Ty>>,
    states: Vec<Option<State>>,
}

fn binary_type(op: BinOp, a: T, b: T) -> Result<T, String> {
    match (op, a, b) {
        (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, T::F32x8, T::F32x8 | T::Num) => Ok(T::F32x8),
        (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, T::Num, T::F32x8) => Ok(T::F32x8),
        (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, T::F32x4, T::F32x4 | T::Num) => Ok(T::F32x4),
        (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, T::Num, T::F32x4) => Ok(T::F32x4),
        (BinOp::Add | BinOp::Sub | BinOp::Mul, T::I32x4, T::I32x4) => Ok(T::I32x4),
        (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod | BinOp::Pow, T::Num, T::Num) => Ok(T::Num),
        (BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge, T::Num, T::Num) => Ok(T::Bool),
        (BinOp::Eq | BinOp::Ne, T::Num, T::Num) | (BinOp::Eq | BinOp::Ne, T::Bool, T::Bool) => Ok(T::Bool),
        (BinOp::And | BinOp::Or, T::Bool, T::Bool) => Ok(T::Bool),
        (op, a, b) => Err(format!("`{op}` on {} and {} is not compiled", a.name(), b.name())),
    }
}

fn binary_result(op: BinOp, a: T, b: T) -> Result<T, String> {
    match binary_type(op, a, b) {
        Ok(ty) => Ok(ty),
        Err(reason) if a.boxable() && b.boxable() => {
            let _ = reason;
            Ok(T::Val)
        }
        Err(reason) => Err(reason),
    }
}

fn collect_vars(function: &Function) -> Result<(Vec<Name>, Vec<Option<Ty>>), String> {
    let mut names: Vec<Name> = function.params.iter().map(|param| param.name.clone()).collect();
    let mut declared: Vec<Option<Ty>> = function.params.iter().map(|param| param.ty).collect();
    let mut first_store: Vec<usize> = vec![usize::MAX; names.len()];
    let mut first_declaration: Vec<usize> = vec![usize::MAX; names.len()];
    for (pc, op) in function.code.iter().enumerate() {
        if let Op::Store(Scope::Local, name, ty) = op {
            let index = match names.iter().position(|known| known == name) {
                Some(index) => index,
                None => {
                    names.push(name.clone());
                    declared.push(None);
                    first_store.push(usize::MAX);
                    first_declaration.push(usize::MAX);
                    names.len() - 1
                }
            };
            first_store[index] = first_store[index].min(pc);
            if let Some(ty) = ty {
                match declared[index] {
                    Some(known) if known != *ty => return Err(format!("${name} is declared with two different types")),
                    _ => declared[index] = Some(*ty),
                }
                first_declaration[index] = first_declaration[index].min(pc);
            }
        }
    }
    for index in 0..names.len() {
        if index >= function.params.len() && declared[index].is_some() && first_store[index] < first_declaration[index] {
            return Err(format!("${} is assigned before it is declared", names[index]));
        }
    }
    if names.len() > 64 {
        return Err("more than 64 local variables".into());
    }
    Ok((names, declared))
}

struct Facts<'a> {
    sigs: &'a HashMap<Name, Sig>,
    gtypes: &'a HashMap<Name, T>,
    closures_ok: bool,
}

fn native_eligible(native: crate::natives::Native) -> bool {
    use crate::natives::Kind;
    !matches!(native.kind(), Kind::Scheduler | Kind::Frame)
        && !native.name().starts_with("raw::")
        && (crate::host::state::handles(native) || native.is_fs() || !(native.is_ffi() || native.is_host()))
}

#[allow(clippy::too_many_arguments)]
fn pass(
    function: &Function,
    facts: &Facts<'_>,
    own: &Sig,
    names: &[Name],
    declared: &[Option<Ty>],
    var_ty: &mut [Option<T>],
) -> Result<(Vec<Option<State>>, bool, bool), String> {
    let sigs = facts.sigs;
    let gtypes = facts.gtypes;
    let index_of = |name: &Name| names.iter().position(|known| known == name);
    let mut states: Vec<Option<State>> = vec![None; function.code.len()];
    let params = function.params.len();
    let mut work = vec![0usize];
    states[0] = Some(State { stack: Vec::new(), consts: Vec::new(), texts: Vec::new(), defined: (1u64 << params) - 1, handlers: Vec::new() });
    let mut progress = false;
    let mut blocked = false;
    let ret = own.ret;

    while let Some(pc) = work.pop() {
        let mut state = states[pc].clone().unwrap_or(State { stack: Vec::new(), consts: Vec::new(), texts: Vec::new(), defined: 0, handlers: Vec::new() });
        let mut low = state.stack.len();
        let op = function.code.get(pc).ok_or("control falls off the end of the function")?;
        let mut successors: Vec<(usize, Option<State>)> = Vec::new();
        macro_rules! pop {
            () => {
                {
                    let value = state.stack.pop().ok_or_else(|| format!("stack underflow at {pc}"))?;
                    low = low.min(state.stack.len());
                    value
                }
            };
        }
        macro_rules! next {
            () => {
                successors.push((pc + 1, None))
            };
        }
        macro_rules! widen {
            ($index:expr) => {{
                var_ty[$index] = Some(T::Val);
                progress = true;
                blocked = true;
                continue;
            }};
        }
        match op {
            Op::Const(Value::Num(_)) => {
                state.stack.push(T::Num);
                next!();
            }
            Op::Const(Value::Bool(_)) => {
                state.stack.push(T::Bool);
                next!();
            }
            Op::Const(Value::Text(_)) => {
                state.stack.push(T::Text);
                next!();
            }
            Op::Const(Value::Nil) => {
                state.stack.push(T::Unit);
                next!();
            }
            Op::Const(_) => {
                state.stack.push(T::Val);
                next!();
            }
            Op::Permute(order) => {
                let count = order.len();
                if state.stack.len() < count {
                    return Err(format!("stack underflow at {pc}"));
                }
                let split = state.stack.len() - count;
                let tys: Vec<T> = order.iter().map(|slot| state.stack[split + slot]).collect();
                state.stack.truncate(split);
                state.stack.extend(tys);
                let consts: Vec<Option<f64>> = order.iter().map(|slot| state.consts.get(split + slot).copied().flatten()).collect();
                let texts: Vec<Option<Rc<str>>> = order.iter().map(|slot| state.texts.get(split + slot).cloned().flatten()).collect();
                state.consts.truncate(split);
                state.consts.extend(consts);
                state.texts.truncate(split);
                state.texts.extend(texts);
                low = state.stack.len();
                next!();
            }
            Op::Dup => {
                let top = *state.stack.last().ok_or_else(|| format!("stack underflow at {pc}"))?;
                if top == T::Block {
                    return Err("a block is duplicated on the stack".into());
                }
                let constant = state.consts.last().copied().flatten();
                let text = state.texts.last().cloned().flatten();
                state.stack.push(top);
                state.consts.truncate(state.stack.len() - 1);
                state.texts.truncate(state.stack.len() - 1);
                state.consts.push(constant);
                state.texts.push(text);
                low = state.stack.len();
                next!();
            }
            Op::Load(Scope::Global, name) => {
                let ty = gtypes.get(name).copied().unwrap_or(T::Val);
                state.stack.push(ty);
                next!();
            }
            Op::Store(Scope::Global, name, declared_here) => {
                let ty = gtypes.get(name).copied().unwrap_or(T::Val);
                if declared_here.is_some() {
                    return Err(format!("declaring global ${name} is not compiled"));
                }
                let value = pop!();
                if !(value == ty || (ty == T::Val && value.boxable())) {
                    return Err(format!("global ${name} holds {} but is assigned {}", ty.name(), value.name()));
                }
                next!();
            }
            Op::IncDec(Scope::Global, name, _, keep) => {
                if gtypes.get(name) != Some(&T::Num) {
                    return Err(format!("global ${name} is not a known number"));
                }
                if *keep != Keep::Nothing {
                    state.stack.push(T::Num);
                }
                next!();
            }
            Op::Compound(Scope::Global, name, binary) => {
                let rhs = pop!();
                let current = gtypes.get(name).copied().unwrap_or(T::Val);
                if current == T::Val {
                    if !rhs.boxable() {
                        return Err("a block is combined with a global".into());
                    }
                } else if binary_type(*binary, current, rhs)? != current {
                    return Err(format!("`{binary}=` would change the type of global ${name}"));
                }
                next!();
            }
            Op::Load(Scope::Local, name) => {
                let index = index_of(name).ok_or_else(|| format!("${name} is never assigned"))?;
                if state.defined & (1 << index) == 0 {
                    return Err(format!("${name} may be read before it is assigned"));
                }
                match var_ty[index] {
                    Some(ty) => {
                        state.stack.push(ty);
                        next!();
                    }
                    None => blocked = true,
                }
            }
            Op::Move(Scope::Local, name) => {
                let index = index_of(name).ok_or_else(|| format!("${name} is never assigned"))?;
                if state.defined & (1 << index) == 0 {
                    return Err(format!("${name} may be moved before it is assigned"));
                }
                match var_ty[index] {
                    Some(ty) => {
                        state.stack.push(ty);
                        state.defined &= !(1 << index);
                        next!();
                    }
                    None => blocked = true,
                }
            }
            Op::Store(Scope::Local, name, _) => {
                let value = pop!();
                let index = index_of(name).ok_or("store to an unknown variable")?;
                let want = declared[index];
                let scalar_target = declared_type(want);
                let stored = if matches!(value, T::Text | T::Unit) { T::Val } else { value };
                match var_ty[index] {
                    None => {
                        var_ty[index] = Some(match scalar_target {
                            Some(target) => target,
                            None if value == T::Block => T::Block,
                            None if want.is_some() => T::Val,
                            None => stored,
                        });
                        progress = true;
                    }
                    Some(known) => {
                        let fits = known == stored || (known == T::Val && value.boxable());
                        if !fits {
                            if scalar_target.is_some() || known == T::Block || value == T::Block {
                                return Err(format!("${name} holds both {} and {}", known.name(), value.name()));
                            }
                            let index = index;
                            widen!(index);
                        }
                    }
                }
                if let Some(target) = scalar_target {
                    if value == T::Val && !matches!(target, T::Num | T::Bool) {
                        return Err(format!("${name} is declared $[{}] but is assigned an untyped value", target.name()));
                    }
                    if value != target && value != T::Val {
                        return Err(format!("${name} is declared $[{}] but holds {}", target.name(), value.name()));
                    }
                }
                state.defined |= 1 << index;
                next!();
            }
            Op::IncDec(Scope::Local, name, _, keep) => {
                let index = index_of(name).ok_or("unknown variable")?;
                if state.defined & (1 << index) == 0 {
                    return Err(format!("${name} may be changed before it is assigned"));
                }
                match var_ty[index] {
                    Some(T::Num) => {}
                    Some(other) => return Err(format!("${name} is a {} and cannot be incremented", other.name())),
                    None => {
                        blocked = true;
                        continue;
                    }
                }
                if *keep != Keep::Nothing {
                    state.stack.push(T::Num);
                }
                next!();
            }
            Op::Compound(Scope::Local, name, binary) => {
                let rhs = pop!();
                let index = index_of(name).ok_or("unknown variable")?;
                if state.defined & (1 << index) == 0 {
                    return Err(format!("${name} may be changed before it is assigned"));
                }
                let Some(current) = var_ty[index] else {
                    blocked = true;
                    continue;
                };
                if !rhs.boxable() || current == T::Block {
                    return Err(format!("`{binary}=` on a block"));
                }
                if current != T::Val {
                    let typed = binary_type(*binary, current, rhs).ok();
                    if typed != Some(current) {
                        if declared_type(declared[index]).is_some() {
                            return Err(format!("`{binary}=` would change the type of ${name}"));
                        }
                        widen!(index);
                    }
                }
                next!();
            }
            Op::Binary(binary) => {
                let b = pop!();
                let a = pop!();
                state.stack.push(binary_result(*binary, a, b)?);
                next!();
            }
            Op::Neg => {
                let value = pop!();
                if !value.boxable() {
                    return Err("negation of a block".into());
                }
                state.stack.push(if matches!(value, T::Num | T::F32x4 | T::I32x4) { value } else { T::Val });
                next!();
            }
            Op::Not => {
                let value = pop!();
                if !value.boxable() {
                    return Err("`not` on a block".into());
                }
                state.stack.push(T::Bool);
                next!();
            }
            Op::AssertBool => {
                let value = pop!();
                if !value.boxable() {
                    return Err("a check on a block".into());
                }
                state.stack.push(T::Bool);
                next!();
            }
            Op::Jump(target) => successors.push((*target, None)),
            Op::JumpFalse(target) => {
                let value = pop!();
                if !value.boxable() {
                    return Err("a condition that is a block".into());
                }
                next!();
                successors.push((*target, None));
            }
            Op::SkipFalse(target) => {
                let value = pop!();
                next!();
                if matches!(value, T::Bool | T::Val) {
                    successors.push((*target, None));
                }
            }
            Op::Call(name, count) => {
                let callee = sigs.get(name).ok_or_else(|| format!("calls `{name}`, which is not compiled"))?;
                if callee.params.len() != *count {
                    return Err(format!("calls `{name}` with the wrong number of arguments"));
                }
                for expected in callee.params.iter().rev() {
                    let given = pop!();
                    let ok = given == *expected
                        || (*expected == T::Val && given.boxable())
                        || (given == T::Val && matches!(expected, T::Num | T::Bool));
                    if !ok {
                        return Err(format!("passes the wrong argument type to `{name}`"));
                    }
                }
                state.stack.push(callee.ret);
                next!();
            }
            Op::Return => {
                let value = pop!();
                let ok = match ret {
                    T::Unit => {
                        if value != T::Unit {
                            if own.ret_declared.is_none() && value.boxable() {
                                return Err(WIDEN_RETURN.into());
                            }
                            false
                        } else {
                            true
                        }
                    }
                    T::Val => value.boxable(),
                    T::Num | T::Bool => value == ret || value == T::Val,
                    other => value == other,
                };
                if !ok {
                    return Err("returns a value that does not match the declared type".into());
                }
            }
            Op::Pop => {
                pop!();
                next!();
            }
            Op::CallNative(native, count) => {
                let name = native.name();
                if state.stack.len() < *count {
                    return Err(format!("stack underflow at {pc}"));
                }
                let split = state.stack.len() - count;
                let typed = typed_native(name, &state.stack[split..], &state.consts[split..], &state.texts[split..]);
                let ty = match typed {
                    Ok(ty) => ty,
                    Err(reason) => {
                        if native_eligible(*native) && state.stack[split..].iter().all(|ty| ty.boxable()) {
                            T::Val
                        } else {
                            return Err(reason);
                        }
                    }
                };
                for _ in 0..*count {
                    pop!();
                }
                state.stack.push(ty);
                next!();
            }
            Op::MakeRecord(info) => {
                for _ in 0..info.fields().len() {
                    if !pop!().boxable() {
                        return Err("a block is stored in a record".into());
                    }
                }
                state.stack.push(T::Val);
                next!();
            }
            Op::MakeVariant(info, tag) => {
                let count = info.variants().get(*tag).ok_or("variant tag out of range")?.fields.len();
                for _ in 0..count {
                    if !pop!().boxable() {
                        return Err("a block is stored in a variant".into());
                    }
                }
                state.stack.push(T::Val);
                next!();
            }
            Op::GetField(_) | Op::Payload(_) => {
                if !pop!().boxable() {
                    return Err("a field of a block".into());
                }
                state.stack.push(T::Val);
                next!();
            }
            Op::SetPath(_) => {
                for _ in 0..2 {
                    if !pop!().boxable() {
                        return Err("a block is stored in a record".into());
                    }
                }
                state.stack.push(T::Val);
                next!();
            }
            Op::IsVariant(..) => {
                if !pop!().boxable() {
                    return Err("a variant test on a block".into());
                }
                state.stack.push(T::Bool);
                next!();
            }
            Op::TryBegin(target) => {
                let mut recovered = state.clone();
                recovered.stack.push(T::Val);
                recovered.consts.truncate(state.stack.len());
                recovered.texts.truncate(state.stack.len());
                recovered.consts.push(None);
                recovered.texts.push(None);
                state.handlers.push(*target);
                successors.push((*target, Some(recovered)));
                next!();
            }
            Op::TryEnd => {
                state.handlers.pop().ok_or("try region ends without starting")?;
                next!();
            }
            Op::Unwrap => {
                if ret == T::Unit && own.ret_declared.is_none() {
                    return Err(WIDEN_RETURN.into());
                }
                if ret != T::Val {
                    return Err("`try` in a function that does not return an arbitrary value".into());
                }
                if !pop!().boxable() {
                    return Err("`try` on a block".into());
                }
                state.stack.push(T::Val);
                next!();
            }
            Op::MakeClosure(_, count) => {
                for _ in 0..*count {
                    if !pop!().boxable() {
                        return Err("a block is captured by a closure".into());
                    }
                }
                state.stack.push(T::Val);
                next!();
            }
            Op::CallValue(count, _) => {
                if !facts.closures_ok {
                    return Err("calls a closure, and some function a closure can name stays on the VM".into());
                }
                for _ in 0..*count {
                    if !pop!().boxable() {
                        return Err("a block is passed to a closure".into());
                    }
                }
                if !pop!().boxable() {
                    return Err("a block is called".into());
                }
                state.stack.push(T::Val);
                next!();
            }
            other => return Err(format!("`{other}` is not compiled")),
        }
        state.consts.truncate(low);
        state.consts.resize(state.stack.len(), None);
        state.texts.truncate(low);
        state.texts.resize(state.stack.len(), None);
        if let Op::Const(Value::Num(n)) = op {
            if let Some(last) = state.consts.last_mut() {
                *last = Some(*n);
            }
        }
        if let Op::Const(Value::Text(text)) = op {
            if let Some(last) = state.texts.last_mut() {
                *last = Some(text.clone());
            }
        }
        for (target, special) in successors {
            if target >= function.code.len() {
                return Err("control falls off the end of the function".into());
            }
            let incoming = special.unwrap_or_else(|| state.clone());
            match &mut states[target] {
                None => {
                    states[target] = Some(incoming);
                    work.push(target);
                }
                Some(existing) => {
                    if existing.stack != incoming.stack {
                        return Err("stack shapes differ where control flow joins".into());
                    }
                    if existing.handlers != incoming.handlers {
                        return Err("try regions differ where control flow joins".into());
                    }
                    let merged = existing.defined & incoming.defined;
                    let mut changed = merged != existing.defined;
                    existing.defined = merged;
                    for (known, other) in existing.consts.iter_mut().zip(&incoming.consts) {
                        if known.is_some() && *known != *other {
                            *known = None;
                            changed = true;
                        }
                    }
                    for (position, (known, other)) in existing.texts.iter_mut().zip(&incoming.texts).enumerate() {
                        if *known != *other {
                            if existing.stack[position] == T::Text {
                                return Err("a text literal differs where control flow joins".into());
                            }
                            if known.is_some() {
                                *known = None;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        work.push(target);
                    }
                }
            }
        }
    }
    Ok((states, progress, blocked))
}

fn lane_const(value: Option<f64>, lanes: usize) -> Option<u8> {
    let value = value?;
    (value.fract() == 0.0 && value >= 0.0 && value < lanes as f64).then_some(value as u8)
}

fn whole_const(value: Option<f64>) -> Option<i32> {
    crate::simd::whole_i32(value?).ok()
}

fn native_type(item: &str, args: &[T], consts: &[Option<f64>]) -> Result<T, String> {
    let name = format!("simd::{item}");
    let need = |count: usize| -> Result<(), String> {
        if args.len() == count { Ok(()) } else { Err(format!("`{name}` is called with the wrong number of arguments")) }
    };
    let bad = || Err(format!("`{name}` is not compiled for {}", args.iter().map(|t| t.name()).collect::<Vec<_>>().join(", ")));
    match item {
        "f32x4" => {
            need(4)?;
            if args.iter().all(|t| *t == T::Num) { Ok(T::F32x4) } else { bad() }
        }
        "splat_f32x4" => {
            need(1)?;
            if args[0] == T::Num { Ok(T::F32x4) } else { bad() }
        }
        "f32x8" => {
            need(2)?;
            if args[0] == T::F32x4 && args[1] == T::F32x4 { Ok(T::F32x8) } else { bad() }
        }
        "splat_f32x8" => {
            need(1)?;
            if args[0] == T::Num { Ok(T::F32x8) } else { bad() }
        }
        "low" | "high" => {
            need(1)?;
            if args[0] == T::F32x8 { Ok(T::F32x4) } else { bad() }
        }
        "load_f32x8" => {
            need(2)?;
            if args[0] == T::Block && args[1] == T::Num { Ok(T::F32x8) } else { bad() }
        }
        "i32x4" => {
            need(4)?;
            if args.iter().all(|t| *t == T::Num) && consts.iter().all(|c| whole_const(*c).is_some()) {
                Ok(T::I32x4)
            } else {
                Err(format!("`{name}` is compiled only with whole-number literals"))
            }
        }
        "splat_i32x4" => {
            need(1)?;
            if args[0] == T::Num && whole_const(consts[0]).is_some() {
                Ok(T::I32x4)
            } else {
                Err(format!("`{name}` is compiled only with a whole-number literal"))
            }
        }
        "lane" => {
            need(2)?;
            if !args[0].is_vector() || args[1] != T::Num {
                return bad();
            }
            lane_const(consts[1], 4).map(|_| T::Num).ok_or_else(|| format!("`{name}` is compiled only with a literal lane index from 0 to 3"))
        }
        "with_lane" => {
            need(3)?;
            if !args[0].is_vector() || args[1] != T::Num || args[2] != T::Num {
                return bad();
            }
            if lane_const(consts[1], 4).is_none() {
                return Err(format!("`{name}` is compiled only with a literal lane index from 0 to 3"));
            }
            if args[0] == T::I32x4 && whole_const(consts[2]).is_none() {
                return Err(format!("`{name}` on an i32x4 is compiled only with a whole-number literal"));
            }
            Ok(args[0])
        }
        "sum" => {
            need(1)?;
            if args[0].is_vector() || args[0] == T::F32x8 { Ok(T::Num) } else { bad() }
        }
        "dot" => {
            need(2)?;
            if args[0] == T::F32x4 && args[1] == T::F32x4 { Ok(T::Num) } else { bad() }
        }
        "min" | "max" => {
            need(2)?;
            if (args[0].is_vector() || args[0] == T::F32x8) && args[0] == args[1] { Ok(args[0]) } else { bad() }
        }
        "abs" => {
            need(1)?;
            if args[0].is_vector() || args[0] == T::F32x8 { Ok(args[0]) } else { bad() }
        }
        "sqrt" => {
            need(1)?;
            if args[0] == T::F32x4 { Ok(T::F32x4) } else { bad() }
        }
        "lt" | "le" | "gt" | "ge" | "eq" => {
            need(2)?;
            if args[0].is_vector() && args[0] == args[1] { Ok(T::I32x4) } else { bad() }
        }
        "select" => {
            need(3)?;
            if args[0] == T::I32x4 && args[1].is_vector() && args[1] == args[2] { Ok(args[1]) } else { bad() }
        }
        "shuffle" => {
            need(2)?;
            if !args[0].is_vector() || args[1] != T::Num {
                return bad();
            }
            match consts[1] {
                Some(mask) if mask.fract() == 0.0 && (0.0..=255.0).contains(&mask) => Ok(args[0]),
                _ => Err(format!("`{name}` is compiled only with a literal mask from 0 to 255")),
            }
        }
        "to_f32x4" => {
            need(1)?;
            if args[0] == T::I32x4 { Ok(T::F32x4) } else { bad() }
        }
        "to_i32x4" => {
            need(1)?;
            if args[0] == T::F32x4 { Ok(T::I32x4) } else { bad() }
        }
        "band" | "bor" | "bxor" => {
            need(2)?;
            if args[0] == T::I32x4 && args[1] == T::I32x4 { Ok(T::I32x4) } else { bad() }
        }
        "shl" | "shr" => {
            need(2)?;
            if args[0] != T::I32x4 || args[1] != T::Num {
                return bad();
            }
            match consts[1] {
                Some(bits) if bits.fract() == 0.0 && (0.0..32.0).contains(&bits) => Ok(T::I32x4),
                _ => Err(format!("`{name}` is compiled only with a literal shift from 0 to 31")),
            }
        }
        "load_f32x4" | "load_i32x4" => {
            need(2)?;
            if args[0] == T::Block && args[1] == T::Num { Ok(if item == "load_f32x4" { T::F32x4 } else { T::I32x4 }) } else { bad() }
        }
        "store" => {
            need(3)?;
            if args[0] == T::Block && args[1] == T::Num && matches!(args[2], T::F32x4 | T::I32x4 | T::F32x8) { Ok(T::Unit) } else { bad() }
        }
        other => Err(format!("`simd::{other}` is not compiled")),
    }
}

fn raw_type(item: &str, args: &[T], texts: &[Option<Rc<str>>]) -> Result<T, String> {
    let name = format!("raw::{item}");
    let little = |text: &Option<Rc<str>>| matches!(text.as_deref(), Some("little" | "big" | "native"));
    match item {
        "size" if args == [T::Block] => Ok(T::Num),
        "static" if args == [T::Text] && texts[0].is_some() && FREESTANDING.with(|flag| flag.get()) => Ok(T::Block),
        "address" if args == [T::Block] && FREESTANDING.with(|flag| flag.get()) => Ok(T::Num),
        "bit_and" | "bit_or" | "bit_xor" | "shift_left" if args == [T::Num, T::Num, T::Num] && FREESTANDING.with(|flag| flag.get()) => Ok(T::Num),
        "shift_right" if args == [T::Num, T::Num, T::Num, T::Bool] && FREESTANDING.with(|flag| flag.get()) => Ok(T::Num),
        "map" if args == [T::Num, T::Num] && FREESTANDING.with(|flag| flag.get()) => Ok(T::Block),
        "load" | "volatile_load" if args.len() == 4 && args[0] == T::Block && args[1] == T::Num && args[2] == T::Text && args[3] == T::Text => {
            if texts[2].as_deref().and_then(type_site).is_none() || !little(&texts[3]) {
                return Err(format!("`{name}` is compiled only with a literal type and a literal byte order"));
            }
            Ok(T::Num)
        }
        "store" | "volatile_store" if args.len() == 5 && args[0] == T::Block && args[1] == T::Num && args[2] == T::Text && args[3] == T::Num && args[4] == T::Text => {
            if texts[2].as_deref().and_then(type_site).is_none() || !little(&texts[4]) {
                return Err(format!("`{name}` is compiled only with a literal type and a literal byte order"));
            }
            Ok(T::Unit)
        }
        "atomic_load" if args.len() == 4 && args[0] == T::Block && args[1] == T::Num && args[2] == T::Text && args[3] == T::Text => {
            atomic_site(&name, texts, 2, 3)?;
            Ok(T::Num)
        }
        "atomic_store" if args.len() == 5 && args[0] == T::Block && args[1] == T::Num && args[2] == T::Text && args[3] == T::Num && args[4] == T::Text => {
            atomic_site(&name, texts, 2, 4)?;
            Ok(T::Unit)
        }
        "atomic_add" | "atomic_sub" | "atomic_and" | "atomic_or" | "atomic_xor" | "atomic_exchange"
            if args.len() == 5 && args[0] == T::Block && args[1] == T::Num && args[2] == T::Text && args[3] == T::Num && args[4] == T::Text =>
        {
            atomic_site(&name, texts, 2, 4)?;
            Ok(T::Num)
        }
        "atomic_cas" if args.len() == 6 && args[0] == T::Block && args[1] == T::Num && args[2] == T::Text && args[3] == T::Num && args[4] == T::Num && args[5] == T::Text => {
            atomic_site(&name, texts, 2, 5)?;
            Ok(T::Num)
        }
        "fence" if args == [T::Text] => {
            if !matches!(texts[0].as_deref(), Some("acquire" | "release" | "acq_rel" | "seq_cst")) {
                return Err(format!("`{name}` is compiled only with a literal acquire, release, acq_rel or seq_cst order"));
            }
            Ok(T::Unit)
        }
        "compiler_fence" if args.is_empty() => Ok(T::Unit),
        "fill" if args == [T::Block, T::Num, T::Num, T::Num] => Ok(T::Unit),
        "blend32" if args == [T::Block, T::Num, T::Num, T::Num, T::Num] => Ok(T::Unit),
        "mask32" if args == [T::Block, T::Num, T::Block, T::Num, T::Num, T::Num] => Ok(T::Unit),
        "copy" if args == [T::Block, T::Num, T::Block, T::Num, T::Num] => Ok(T::Unit),
        _ => Err(format!("`{name}` is not compiled for this call")),
    }
}

fn atomic_site(name: &str, texts: &[Option<Rc<str>>], type_index: usize, order_index: usize) -> Result<u32, String> {
    match texts[type_index].as_deref().and_then(type_site) {
        Some(site) if site < 8 => {}
        _ => return Err(format!("`{name}` is compiled only with a literal integer type")),
    }
    if !matches!(texts[order_index].as_deref(), Some("relaxed" | "acquire" | "release" | "acq_rel" | "seq_cst")) {
        return Err(format!("`{name}` is compiled only with a literal memory order"));
    }
    Ok(texts[type_index].as_deref().and_then(type_site).unwrap_or(0))
}

fn calc_type(item: &str, args: &[T]) -> Result<T, String> {
    let arity = match item {
        "pi" | "tau" | "e" | "infinity" | "nan" => 0,
        "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "sqrt" | "cbrt" | "exp" | "ln" | "log2" | "log10" | "floor"
        | "ceil" | "round" | "trunc" | "fract" | "abs" | "sign" | "radians" | "degrees" | "is_nan" => 1,
        "atan2" | "pow" | "log" | "min" | "max" | "hypot" => 2,
        "clamp" | "lerp" | "inverse_lerp" | "smoothstep" => 3,
        other => return Err(format!("`calc::{other}` is not compiled")),
    };
    if args.len() != arity || args.iter().any(|t| *t != T::Num) {
        return Err(format!("`calc::{item}` is compiled only for {arity} numbers"));
    }
    Ok(if item == "is_nan" { T::Bool } else { T::Num })
}

fn analyze(function: &Function, facts: &Facts<'_>) -> Result<Plan, String> {
    let (names, declared) = collect_vars(function)?;
    let own = facts.sigs.get(&function.name).ok_or("the function has no signature")?.clone();
    let mut var_ty: Vec<Option<T>> = names.iter().enumerate().map(|(index, _)| own.params.get(index).copied()).collect();
    for _ in 0..24 {
        let (states, progress, blocked) = pass(function, facts, &own, &names, &declared, &mut var_ty)?;
        if !blocked {
            let vars = names
                .into_iter()
                .zip(var_ty)
                .map(|(name, ty)| ty.map(|ty| (name, ty)).ok_or("a variable's type could not be inferred"))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Plan { vars, declared, states });
        }
        if !progress {
            break;
        }
    }
    Err("a variable's type could not be inferred".into())
}

pub(crate) struct Report {
    pub function: String,
    pub frame: u32,
    pub clif: String,
}

thread_local! {
    pub(crate) static REPORTS: RefCell<Vec<Report>> = const { RefCell::new(Vec::new()) };
    pub(crate) static CAPTURE_IR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(crate) static FREESTANDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[repr(C)]
pub struct Ctx {
    pub fault: u32,
    pub depth: u32,
    pub limit: u32,
    pub site: u32,
    pub a: f64,
    pub b: f64,
    pub trace_len: u32,
    pub padding: u32,
    pub trace: [u32; 64],
    pub cells: *mut u64,
    pub heap: *mut Heap,
    pub tables: *const Tables,
    pub host: *mut (),
    pub jit: *mut Jit,
}

pub fn fault_text(ctx: &Ctx) -> String {
    match ctx.fault {
        FAULT_DIVISION => "division by zero".into(),
        FAULT_ACCESS | FAULT_RANGE | FAULT_PLAIN | FAULT_EXACT => fault_message(ctx.fault, ctx.site, ctx.a, ctx.b),
        _ => "too much recursion".into(),
    }
}

const CELLS_OFFSET: i32 = std::mem::offset_of!(Ctx, cells) as i32;

fn global_uses(function: &Function) -> Vec<(Name, bool)> {
    let mut uses: Vec<(Name, bool)> = Vec::new();
    for op in &function.code {
        let (name, writes) = match op {
            Op::Load(Scope::Global, name) => (name, false),
            Op::Store(Scope::Global, name, _) | Op::IncDec(Scope::Global, name, _, _) | Op::Compound(Scope::Global, name, _) => (name, true),
            _ => continue,
        };
        match uses.iter_mut().find(|(known, _)| known == name) {
            Some(entry) => entry.1 |= writes,
            None => uses.push((name.clone(), writes)),
        }
    }
    uses
}

pub fn global_hints(programs: &[&Function]) -> HashMap<Name, Ty> {
    let mut found: HashMap<Name, Option<Ty>> = HashMap::new();
    let mut note = |name: &Name, ty: Ty| {
        let entry = found.entry(name.clone()).or_insert(Some(ty));
        if *entry != Some(ty) {
            *entry = None;
        }
    };
    for function in programs {
        for (at, op) in function.code.iter().enumerate() {
            let Op::Store(Scope::Global, name, declared) = op else { continue };
            match declared {
                Some(ty @ (Ty::Num | Ty::Bool)) => note(name, *ty),
                Some(_) => note(name, Ty::Nil),
                None => match at.checked_sub(1).map(|before| &function.code[before]) {
                    Some(Op::Const(Value::Num(_))) => note(name, Ty::Num),
                    Some(Op::Const(Value::Bool(_))) => note(name, Ty::Bool),
                    Some(Op::Const(_)) => note(name, Ty::Nil),
                    _ => {}
                },
            }
        }
    }
    found.into_iter().filter_map(|(name, ty)| ty.filter(|ty| matches!(ty, Ty::Num | Ty::Bool)).map(|ty| (name, ty))).collect()
}

macro_rules! helpers {
    ($(fn $name:ident($($arg:ident),+) $body:block)*) => {
        $(extern "C" fn $name($($arg: f64),+) -> f64 $body)*
    };
}

helpers! {
    fn helper_pow(a, b) { a.powf(b) }
    fn helper_fmod(a, b) { a % b }
    fn helper_sin(a) { a.sin() }
    fn helper_cos(a) { a.cos() }
    fn helper_tan(a) { a.tan() }
    fn helper_asin(a) { a.asin() }
    fn helper_acos(a) { a.acos() }
    fn helper_atan(a) { a.atan() }
    fn helper_atan2(a, b) { a.atan2(b) }
    fn helper_sinh(a) { a.sinh() }
    fn helper_cosh(a) { a.cosh() }
    fn helper_tanh(a) { a.tanh() }
    fn helper_cbrt(a) { a.cbrt() }
    fn helper_exp(a) { a.exp() }
    fn helper_ln(a) { a.ln() }
    fn helper_log2(a) { a.log2() }
    fn helper_log10(a) { a.log10() }
    fn helper_round(a) { a.round() }
    fn helper_sign(a) { if a == 0.0 { 0.0 } else { a.signum() } }
    fn helper_hypot(a, b) { a.hypot(b) }
}

const MATH_HELPERS: [(&str, usize, *const u8); 20] = [
    ("pow", 2, helper_pow as *const u8),
    ("fmod", 2, helper_fmod as *const u8),
    ("sin", 1, helper_sin as *const u8),
    ("cos", 1, helper_cos as *const u8),
    ("tan", 1, helper_tan as *const u8),
    ("asin", 1, helper_asin as *const u8),
    ("acos", 1, helper_acos as *const u8),
    ("atan", 1, helper_atan as *const u8),
    ("atan2", 2, helper_atan2 as *const u8),
    ("sinh", 1, helper_sinh as *const u8),
    ("cosh", 1, helper_cosh as *const u8),
    ("tanh", 1, helper_tanh as *const u8),
    ("cbrt", 1, helper_cbrt as *const u8),
    ("exp", 1, helper_exp as *const u8),
    ("ln", 1, helper_ln as *const u8),
    ("log2", 1, helper_log2 as *const u8),
    ("log10", 1, helper_log10 as *const u8),
    ("round", 1, helper_round as *const u8),
    ("sign", 1, helper_sign as *const u8),
    ("hypot", 2, helper_hypot as *const u8),
];

type Thunk = extern "C" fn(*mut Ctx, *const [u64; 2], *mut [u8; 32]) -> u64;

struct Entry {
    name: Name,
    thunk: Thunk,
    params: Vec<T>,
    declared: Vec<Option<Ty>>,
    ret: T,
    uses: Vec<(usize, bool)>,
}

pub struct Jit {
    entries: HashMap<Name, Rc<Entry>>,
    report: Vec<(Name, Result<(), String>)>,
    ctx: Box<Ctx>,
    names: Vec<Name>,
    cells: Vec<(Name, T)>,
    heap: Box<Heap>,
    _tables: Rc<RefCell<Tables>>,
    busy: bool,
    _module: JITModule,
}

fn pack(bytes: &[u8]) -> [u64; 2] {
    let word = |at: usize| u64::from_le_bytes(std::array::from_fn(|i| bytes[at + i]));
    [word(0), word(8)]
}

#[derive(Clone, Copy)]
enum Coverage {
    Opaque,
    Constant(ir::Value),
    Mask(ir::Value),
}

fn block_args(values: &[ir::Value]) -> Vec<BlockArg> {
    values.iter().map(|value| BlockArg::Value(*value)).collect()
}

struct Faults {
    recursion: Option<ir::Block>,
    exit: ir::Block,
}

struct Emit<'f> {
    findex: u32,
    pc: u32,
    b: FunctionBuilder<'f>,
    ctx_ptr: ir::Value,
    faults: Faults,
    math: HashMap<&'static str, ir::FuncRef>,
    rt: HashMap<&'static str, ir::FuncRef>,
    asm: HashMap<&'static str, ir::FuncRef>,
    cells: Rc<HashMap<Name, (usize, T)>>,
    dest: Option<ir::Value>,
    tables: Rc<RefCell<Tables>>,
    fault_to: ir::Block,
    body_depth: ir::Value,
    entry_depth: ir::Value,
    owned: Vec<Variable>,
    function: Name,
    sigs: Rc<HashMap<Name, Sig>>,
    config: cranelift_codegen::isa::TargetFrontendConfig,
}

impl Emit<'_> {
    fn cell(&mut self, name: &Name) -> (ir::Value, T) {
        let (index, ty) = self.cells[name];
        let base = self.b.ins().load(types::I64, MemFlagsData::trusted(), self.ctx_ptr, CELLS_OFFSET);
        (self.b.ins().iadd_imm_s(base, (index * 8) as i64), ty)
    }

    fn cell_load(&mut self, name: &Name) -> ir::Value {
        let (address, ty) = self.cell(name);
        self.b.ins().load(ty.clif(), MemFlagsData::trusted(), address, 0)
    }

    fn cell_store(&mut self, name: &Name, value: ir::Value) {
        let (address, _) = self.cell(name);
        self.b.ins().store(MemFlagsData::trusted(), value, address, 0);
    }

    fn math(&mut self, name: &str, args: &[ir::Value]) -> ir::Value {
        let target = self.math[name];
        let call = self.b.ins().call(target, args);
        self.b.inst_results(call)[0]
    }

    fn raise(&mut self, code: u32, site: u32, a: ir::Value, b: ir::Value) {
        let code = self.b.ins().iconst(types::I32, i64::from(code));
        let site = self.b.ins().iconst(types::I32, i64::from(site));
        let flags = MemFlagsData::trusted();
        self.b.ins().store(flags, code, self.ctx_ptr, FAULT_OFFSET);
        self.b.ins().store(flags, site, self.ctx_ptr, SITE_OFFSET);
        self.b.ins().store(flags, a, self.ctx_ptr, A_OFFSET);
        self.b.ins().store(flags, b, self.ctx_ptr, B_OFFSET);
        let function = self.b.ins().iconst(types::I32, i64::from(self.findex));
        let pc = self.b.ins().iconst(types::I32, i64::from(self.pc));
        let one = self.b.ins().iconst(types::I32, 1);
        self.b.ins().store(flags, one, self.ctx_ptr, TRACE_LEN_OFFSET);
        self.b.ins().store(flags, function, self.ctx_ptr, TRACE_OFFSET);
        self.b.ins().store(flags, pc, self.ctx_ptr, TRACE_OFFSET + 4);
        let target = self.fault_to;
        self.b.ins().jump(target, &[]);
    }

    fn append_trace(&mut self) {
        let flags = MemFlagsData::trusted();
        let length = self.b.ins().load(types::I32, flags, self.ctx_ptr, TRACE_LEN_OFFSET);
        let room = self.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, length, TRACE_CAP);
        let record = self.b.create_block();
        let done = self.b.create_block();
        self.b.ins().brif(room, record, &[], done, &[]);
        self.b.switch_to_block(record);
        let wide = self.b.ins().uextend(types::I64, length);
        let scaled = self.b.ins().ishl_imm(wide, 3);
        let base = self.b.ins().iadd(self.ctx_ptr, scaled);
        let function = self.b.ins().iconst(types::I32, i64::from(self.findex));
        let pc = self.b.ins().iconst(types::I32, i64::from(self.pc));
        self.b.ins().store(flags, function, base, TRACE_OFFSET);
        self.b.ins().store(flags, pc, base, TRACE_OFFSET + 4);
        let next = self.b.ins().iadd_imm_s(length, 1);
        self.b.ins().store(flags, next, self.ctx_ptr, TRACE_LEN_OFFSET);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
        let target = self.fault_to;
        self.b.ins().jump(target, &[]);
    }

    fn rt(&mut self, name: &'static str, args: &[ir::Value]) -> ir::Value {
        let target = self.rt[name];
        let mut all = vec![self.ctx_ptr];
        all.extend_from_slice(args);
        let call = self.b.ins().call(target, &all);
        match self.b.inst_results(call).first() {
            Some(result) => *result,
            None => self.b.ins().iconst(types::I64, 0),
        }
    }

    fn word(&mut self, value: u32) -> ir::Value {
        self.b.ins().iconst(types::I32, i64::from(value))
    }

    fn check_fault(&mut self, append: bool) {
        let fault = self.b.ins().load(types::I32, MemFlagsData::trusted(), self.ctx_ptr, FAULT_OFFSET);
        let failed = self.b.create_block();
        let next = self.b.create_block();
        self.b.set_cold_block(failed);
        self.b.ins().brif(fault, failed, &[], next, &[]);
        self.b.switch_to_block(failed);
        if append {
            self.append_trace();
        } else {
            let flags = MemFlagsData::trusted();
            let function = self.b.ins().iconst(types::I32, i64::from(self.findex));
            let pc = self.b.ins().iconst(types::I32, i64::from(self.pc));
            let one = self.b.ins().iconst(types::I32, 1);
            self.b.ins().store(flags, one, self.ctx_ptr, TRACE_LEN_OFFSET);
            self.b.ins().store(flags, function, self.ctx_ptr, TRACE_OFFSET);
            self.b.ins().store(flags, pc, self.ctx_ptr, TRACE_OFFSET + 4);
            let target = self.fault_to;
            self.b.ins().jump(target, &[]);
        }
        self.b.switch_to_block(next);
    }

    fn constant(&mut self, value: Value) -> ir::Value {
        let index = self.tables.borrow_mut().constant(value);
        let index = self.word(index);
        self.rt("h_const", &[index])
    }

    fn boxed(&mut self, value: ir::Value, ty: T, text: Option<&Rc<str>>) -> ir::Value {
        match ty {
            T::Val => value,
            T::Num => self.rt("h_num", &[value]),
            T::Bool => {
                let wide = self.b.ins().uextend(types::I32, value);
                self.rt("h_bool", &[wide])
            }
            T::F32x4 | T::I32x4 => {
                let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 16, 4));
                let pointer = self.b.ins().stack_addr(types::I64, slot, 0);
                self.b.ins().store(vector_flags(), value, pointer, 0);
                let kind = self.word(if ty == T::F32x4 { 0 } else { 1 });
                self.rt("h_vec", &[kind, pointer])
            }
            T::F32x8 => {
                let kind = self.word(2);
                self.rt("h_vec", &[kind, value])
            }
            T::Text => {
                let literal = text.cloned().unwrap_or_else(|| "".into());
                self.constant(Value::Text(literal))
            }
            T::Unit | T::Block => self.constant(Value::Nil),
        }
    }

    fn arguments(&mut self, values: &[ir::Value], tys: &[T], texts: &[Option<Rc<str>>]) -> (ir::Value, ir::Value) {
        let count = values.len();
        if count == 0 {
            let none = self.b.ins().iconst(types::I64, 0);
            let zero = self.word(0);
            return (none, zero);
        }
        let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, (count * 8) as u32, 3));
        let pointer = self.b.ins().stack_addr(types::I64, slot, 0);
        for (index, value) in values.iter().enumerate() {
            let handle = self.boxed(*value, tys[index], texts[index].as_ref());
            self.b.ins().store(MemFlagsData::trusted(), handle, pointer, (index * 8) as i32);
        }
        let count = self.word(count as u32);
        (pointer, count)
    }

    fn truth(&mut self, value: ir::Value, ty: T, text: Option<&Rc<str>>) -> ir::Value {
        let handle = self.boxed(value, ty, text);
        let flag = self.rt("h_truth", &[handle]);
        self.check_fault(false);
        self.b.ins().ireduce(types::I8, flag)
    }

    fn epilogue(&mut self) {
        let owned = self.owned.clone();
        for variable in owned {
            let handle = self.b.use_var(variable);
            self.rt("h_drop", &[handle]);
        }
        let depth = self.entry_depth;
        self.b.ins().store(MemFlagsData::trusted(), depth, self.ctx_ptr, DEPTH_OFFSET);
    }

    fn guard(&mut self, ok: ir::Value, code: u32, site: u32, a: ir::Value, b: ir::Value) {
        let fail = self.b.create_block();
        let next = self.b.create_block();
        self.b.set_cold_block(fail);
        self.b.ins().brif(ok, next, &[], fail, &[]);
        self.b.switch_to_block(fail);
        self.raise(code, site, a, b);
        self.b.switch_to_block(next);
    }

    fn address(&mut self, block: ir::Value, offset: ir::Value, width: i64, site: u32) -> ir::Value {
        let flags = MemFlagsData::trusted().with_readonly(true).with_can_move(true);
        let base = self.b.ins().load(types::I64, flags, block, 0);
        let len = self.b.ins().load(types::I64, flags, block, 8);
        let index = self.b.ins().fcvt_to_sint_sat(types::I64, offset);
        let back = self.b.ins().fcvt_from_sint(types::F64, index);
        let whole = self.b.ins().fcmp(FloatCC::Equal, back, offset);
        let inside = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, index, len);
        let end = self.b.ins().iadd_imm_s(index, width);
        let fits = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, end, len);
        let both = self.b.ins().band(whole, inside);
        let ok = self.b.ins().band(both, fits);
        let size = self.b.ins().fcvt_from_sint(types::F64, len);
        self.guard(ok, FAULT_ACCESS, site, offset, size);
        self.b.ins().iadd(base, index)
    }

    fn span(&mut self, block: ir::Value, offset: ir::Value, length: ir::Value) -> (ir::Value, ir::Value) {
        let flags = MemFlagsData::trusted().with_readonly(true).with_can_move(true);
        let base = self.b.ins().load(types::I64, flags, block, 0);
        let len = self.b.ins().load(types::I64, flags, block, 8);
        let start = self.b.ins().fcvt_to_sint_sat(types::I64, offset);
        let count = self.b.ins().fcvt_to_sint_sat(types::I64, length);
        let start_back = self.b.ins().fcvt_from_sint(types::F64, start);
        let count_back = self.b.ins().fcvt_from_sint(types::F64, count);
        let start_whole = self.b.ins().fcmp(FloatCC::Equal, start_back, offset);
        let count_whole = self.b.ins().fcmp(FloatCC::Equal, count_back, length);
        let start_inside = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, start, len);
        let remaining = self.b.ins().isub(len, start);
        let count_inside = self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, count, remaining);
        let wholes = self.b.ins().band(start_whole, count_whole);
        let insides = self.b.ins().band(start_inside, count_inside);
        let ok = self.b.ins().band(wholes, insides);
        let size = self.b.ins().fcvt_from_sint(types::F64, len);
        self.guard(ok, FAULT_ACCESS, 0, offset, size);
        (self.b.ins().iadd(base, start), count)
    }

    fn whole_color(&mut self, value: ir::Value) -> ir::Value {
        let wide = self.b.ins().fcvt_to_uint_sat(types::I64, value);
        self.b.ins().ireduce(types::I32, wide)
    }

    fn blend_loop(&mut self, destination: ir::Value, bytes: ir::Value, color: ir::Value, coverage: Coverage) {
        let flags = MemFlagsData::trusted();
        let head = self.b.create_block();
        let body = self.b.create_block();
        let done = self.b.create_block();
        let index = self.b.append_block_param(head, types::I64);
        let zero = self.b.ins().iconst(types::I64, 0);
        self.b.ins().jump(head, &block_args(&[zero]));
        self.b.switch_to_block(head);
        let more = self.b.ins().icmp(IntCC::SignedLessThan, index, bytes);
        self.b.ins().brif(more, body, &[], done, &[]);
        self.b.switch_to_block(body);
        let pointer = self.b.ins().iadd(destination, index);
        if let Coverage::Opaque = coverage {
            let opaque = self.b.ins().bor_imm_u(color, 0xff00_0000);
            self.b.ins().store(flags, opaque, pointer, 0);
            let next = self.b.ins().iadd_imm_s(index, 4);
            self.b.ins().jump(head, &block_args(&[next]));
            self.b.switch_to_block(done);
            return;
        }
        let alpha = match coverage {
            Coverage::Opaque => unreachable!(),
            Coverage::Constant(alpha) => alpha,
            Coverage::Mask(mask) => {
                let pixel = self.b.ins().ushr_imm_u(index, 2);
                let source = self.b.ins().iadd(mask, pixel);
                self.b.ins().uload8(types::I32, flags, source, 0)
            }
        };
        let under = self.b.ins().load(types::I32, flags, pointer, 0);
        let full = self.b.ins().iconst(types::I32, 255);
        let inverse = self.b.ins().isub(full, alpha);
        let red_blue = self.blend_lanes(under, color, alpha, inverse, 0x00ff_00ff);
        let under_green = self.b.ins().ushr_imm_u(under, 8);
        let color_green = self.b.ins().ushr_imm_u(color, 8);
        let green = self.blend_lanes(under_green, color_green, alpha, inverse, 0x0000_00ff);
        let green = self.b.ins().ishl_imm_u(green, 8);
        let joined = self.b.ins().bor(red_blue, green);
        let opaque = self.b.ins().bor_imm_u(joined, 0xff00_0000);
        let skip = self.b.ins().icmp_imm_s(IntCC::Equal, alpha, 0);
        let result = self.b.ins().select(skip, under, opaque);
        self.b.ins().store(flags, result, pointer, 0);
        let next = self.b.ins().iadd_imm_s(index, 4);
        self.b.ins().jump(head, &block_args(&[next]));
        self.b.switch_to_block(done);
    }

    fn blend_lanes(&mut self, under: ir::Value, over: ir::Value, alpha: ir::Value, inverse: ir::Value, lanes: i64) -> ir::Value {
        let under = self.b.ins().band_imm_u(under, lanes);
        let over = self.b.ins().band_imm_u(over, lanes);
        let under = self.b.ins().imul(under, inverse);
        let over = self.b.ins().imul(over, alpha);
        let sum = self.b.ins().iadd(under, over);
        let sum = self.b.ins().iadd_imm_u(sum, 0x0080_0080 & (lanes | (lanes << 8)));
        let carry = self.b.ins().ushr_imm_u(sum, 8);
        let carry = self.b.ins().band_imm_u(carry, lanes);
        let sum = self.b.ins().iadd(sum, carry);
        let sum = self.b.ins().ushr_imm_u(sum, 8);
        self.b.ins().band_imm_u(sum, lanes)
    }

    fn raw(&mut self, item: &str, args: &[ir::Value], texts: &[Option<Rc<str>>]) -> ir::Value {
        match item {
            "size" => {
                let flags = MemFlagsData::trusted().with_readonly(true).with_can_move(true);
                let len = self.b.ins().load(types::I64, flags, args[0], 8);
                self.b.ins().fcvt_from_sint(types::F64, len)
            }
            "address" => {
                let base = self.b.ins().load(types::I64, MemFlagsData::trusted(), args[0], 0);
                self.b.ins().fcvt_from_uint(types::F64, base)
            }
            "bit_and" | "bit_or" | "bit_xor" | "shift_left" | "shift_right" => self.bits(item, args),
            "map" => {
                let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 16, 3));
                let base = self.b.ins().fcvt_to_uint_sat(types::I64, args[0]);
                let length = self.b.ins().fcvt_to_uint_sat(types::I64, args[1]);
                let address = self.b.ins().stack_addr(types::I64, slot, 0);
                self.b.ins().store(MemFlagsData::trusted(), base, address, 0);
                self.b.ins().store(MemFlagsData::trusted(), length, address, 8);
                address
            }
            "fill" => {
                let (destination, length) = self.span(args[0], args[1], args[2]);
                let flags = MemFlagsData::trusted();
                let _ = flags;
                let whole = self.b.ins().fcvt_to_sint_sat(types::I64, args[3]);
                let back = self.b.ins().fcvt_from_sint(types::F64, whole);
                let is_whole = self.b.ins().fcmp(FloatCC::Equal, back, args[3]);
                let above = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, whole, 0);
                let below = self.b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, whole, 255);
                let in_range = self.b.ins().band(above, below);
                let ok = self.b.ins().band(is_whole, in_range);
                let zero = self.b.ins().f64const(0.0);
                self.guard(ok, FAULT_RANGE, 0, args[3], zero);
                let byte = self.b.ins().ireduce(types::I8, whole);
                let config = self.config;
                self.b.call_memset(config, destination, byte, length);
                self.b.ins().iconst(types::I8, 0)
            }
            "blend32" => {
                let four = self.b.ins().f64const(4.0);
                let bytes = self.b.ins().fmul(args[2], four);
                let (destination, length) = self.span(args[0], args[1], bytes);
                let color = self.whole_color(args[3]);
                let alpha = self.b.ins().fcvt_to_sint_sat(types::I64, args[4]);
                let low = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, alpha, 0);
                let high = self.b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, alpha, 255);
                let ok = self.b.ins().band(low, high);
                let zero = self.b.ins().f64const(0.0);
                self.guard(ok, FAULT_RANGE, 0, args[4], zero);
                let alpha = self.b.ins().ireduce(types::I32, alpha);
                let solid = self.b.create_block();
                let mixed = self.b.create_block();
                let joined = self.b.create_block();
                let full = self.b.ins().icmp_imm_s(IntCC::Equal, alpha, 255);
                self.b.ins().brif(full, solid, &[], mixed, &[]);
                self.b.switch_to_block(solid);
                self.blend_loop(destination, length, color, Coverage::Opaque);
                self.b.ins().jump(joined, &[]);
                self.b.switch_to_block(mixed);
                self.blend_loop(destination, length, color, Coverage::Constant(alpha));
                self.b.ins().jump(joined, &[]);
                self.b.switch_to_block(joined);
                self.b.ins().iconst(types::I8, 0)
            }
            "mask32" => {
                let four = self.b.ins().f64const(4.0);
                let bytes = self.b.ins().fmul(args[4], four);
                let (destination, length) = self.span(args[0], args[1], bytes);
                let (mask, _) = self.span(args[2], args[3], args[4]);
                let color = self.whole_color(args[5]);
                self.blend_loop(destination, length, color, Coverage::Mask(mask));
                self.b.ins().iconst(types::I8, 0)
            }
            "copy" => {
                let (destination, length) = self.span(args[2], args[3], args[4]);
                let (source, _) = self.span(args[0], args[1], args[4]);
                let config = self.config;
                self.b.call_memmove(config, destination, source, length);
                self.b.ins().iconst(types::I8, 0)
            }
            "fence" | "compiler_fence" => {
                self.b.ins().fence();
                self.b.ins().iconst(types::I8, 0)
            }
            item if item.starts_with("atomic_") => self.atomic(&item["atomic_".len()..], args, texts),
            "load" | "volatile_load" => {
                let name = texts[2].as_deref().unwrap_or("u8");
                let site = type_site(name).unwrap_or(0);
                let width = type_width(site);
                let big = is_big(&texts[3]) && width > 1;
                let pointer = self.address(args[0], args[1], width, site);
                let flags = if item.starts_with("volatile") { MemFlagsData::new().with_volatile(true) } else { MemFlagsData::new().with_notrap() };
                match site {
                    8 | 9 => {
                        let (bits, float) = if site == 8 { (types::I32, types::F32) } else { (types::I64, types::F64) };
                        let mut raw = self.b.ins().load(bits, flags, pointer, 0);
                        if big {
                            raw = self.b.ins().bswap(raw);
                        }
                        let value = self.b.ins().bitcast(float, vector_flags(), raw);
                        if site == 8 { self.b.ins().fpromote(types::F64, value) } else { value }
                    }
                    6 | 7 => {
                        let mut raw = self.b.ins().load(types::I64, flags, pointer, 0);
                        if big {
                            raw = self.b.ins().bswap(raw);
                        }
                        let value = if site == 7 {
                            self.b.ins().fcvt_from_sint(types::F64, raw)
                        } else {
                            self.b.ins().fcvt_from_uint(types::F64, raw)
                        };
                        let magnitude = self.b.ins().fabs(value);
                        let limit = self.b.ins().f64const(EXACT_LIMIT);
                        let ok = self.b.ins().fcmp(FloatCC::LessThanOrEqual, magnitude, limit);
                        let zero = self.b.ins().f64const(0.0);
                        self.guard(ok, FAULT_EXACT, site, zero, zero);
                        value
                    }
                    _ => {
                        let narrow = int_type(site);
                        let mut value = self.b.ins().load(narrow, flags, pointer, 0);
                        if big {
                            value = self.b.ins().bswap(value);
                        }
                        let wide = if site % 2 == 1 { self.b.ins().sextend(types::I64, value) } else { self.b.ins().uextend(types::I64, value) };
                        self.b.ins().fcvt_from_sint(types::F64, wide)
                    }
                }
            }
            _ => {
                let name = texts[2].as_deref().unwrap_or("u8");
                let site = type_site(name).unwrap_or(0);
                let width = type_width(site);
                let big = is_big(&texts[4]) && width > 1;
                let pointer = self.address(args[0], args[1], width, site);
                let flags = if item.starts_with("volatile") { MemFlagsData::new().with_volatile(true) } else { MemFlagsData::new().with_notrap() };
                let value = args[3];
                match site {
                    8 | 9 => {
                        let bits = if site == 8 { types::I32 } else { types::I64 };
                        let narrow = if site == 8 { self.b.ins().fdemote(types::F32, value) } else { value };
                        let mut raw = self.b.ins().bitcast(bits, vector_flags(), narrow);
                        if big {
                            raw = self.b.ins().bswap(raw);
                        }
                        self.b.ins().store(flags, raw, pointer, 0);
                    }
                    6 | 7 => {
                        let (low, high) = if site == 7 { (-9_223_372_036_854_775_808.0, 9_223_372_036_854_775_807.0) } else { (0.0, 18_446_744_073_709_551_615.0) };
                        let floor = self.b.ins().floor(value);
                        let whole = self.b.ins().fcmp(FloatCC::Equal, floor, value);
                        let low_value = self.b.ins().f64const(low);
                        let high_value = self.b.ins().f64const(high);
                        let above = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, value, low_value);
                        let below = self.b.ins().fcmp(FloatCC::LessThanOrEqual, value, high_value);
                        let in_range = self.b.ins().band(above, below);
                        let ok = self.b.ins().band(whole, in_range);
                        let zero = self.b.ins().f64const(0.0);
                        self.guard(ok, FAULT_RANGE, site, value, zero);
                        let mut raw = if site == 7 {
                            self.b.ins().fcvt_to_sint_sat(types::I64, value)
                        } else {
                            self.b.ins().fcvt_to_uint_sat(types::I64, value)
                        };
                        if big {
                            raw = self.b.ins().bswap(raw);
                        }
                        self.b.ins().store(flags, raw, pointer, 0);
                    }
                    _ => {
                        let (low, high) = bounds_of(site);
                        let whole_value = self.b.ins().fcvt_to_sint_sat(types::I64, value);
                        let back = self.b.ins().fcvt_from_sint(types::F64, whole_value);
                        let whole = self.b.ins().fcmp(FloatCC::Equal, back, value);
                        let above = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, whole_value, low);
                        let below = self.b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, whole_value, high);
                        let in_range = self.b.ins().band(above, below);
                        let ok = self.b.ins().band(whole, in_range);
                        let zero = self.b.ins().f64const(0.0);
                        self.guard(ok, FAULT_RANGE, site, value, zero);
                        let mut narrow = self.b.ins().ireduce(int_type(site), whole_value);
                        if big {
                            narrow = self.b.ins().bswap(narrow);
                        }
                        self.b.ins().store(flags, narrow, pointer, 0);
                    }
                }
                self.b.ins().iconst(types::I8, 0)
            }
        }
    }

    fn bits(&mut self, item: &str, args: &[ir::Value]) -> ir::Value {
        let width = self.b.ins().fcvt_to_sint_sat(types::I64, args[2]);
        let narrow = self.b.ins().icmp_imm_s(IntCC::Equal, width, 8);
        let half = self.b.ins().icmp_imm_s(IntCC::Equal, width, 16);
        let word = self.b.ins().icmp_imm_s(IntCC::Equal, width, 32);
        let either = self.b.ins().bor(narrow, half);
        let supported = self.b.ins().bor(either, word);
        let zero = self.b.ins().f64const(0.0);
        self.guard(supported, FAULT_RANGE, 5, args[2], zero);
        let one = self.b.ins().iconst(types::I64, 1);
        let top = self.b.ins().ishl(one, width);
        let mask = self.b.ins().iadd_imm_s(top, -1);
        let left = self.bit_value(args[0], width, mask);
        let raw = if item.starts_with("shift") {
            let amount = self.b.ins().fcvt_to_sint_sat(types::I64, args[1]);
            let back = self.b.ins().fcvt_from_sint(types::F64, amount);
            let whole = self.b.ins().fcmp(FloatCC::Equal, back, args[1]);
            let inside = self.b.ins().icmp(IntCC::UnsignedLessThan, amount, width);
            let ok = self.b.ins().band(whole, inside);
            self.guard(ok, FAULT_RANGE, 5, args[1], zero);
            if item == "shift_left" {
                self.b.ins().ishl(left, amount)
            } else {
                let full = self.b.ins().iconst(types::I64, 64);
                let spare = self.b.ins().isub(full, width);
                let raised = self.b.ins().ishl(left, spare);
                let signed = self.b.ins().sshr(raised, spare);
                let arithmetic = self.b.ins().sshr(signed, amount);
                let logical = self.b.ins().ushr(left, amount);
                let shown = self.b.ins().select(args[3], arithmetic, logical);
                return self.b.ins().fcvt_from_sint(types::F64, shown);
            }
        } else {
            let right = self.bit_value(args[1], width, mask);
            match item {
                "bit_and" => self.b.ins().band(left, right),
                "bit_or" => self.b.ins().bor(left, right),
                _ => self.b.ins().bxor(left, right),
            }
        };
        let kept = self.b.ins().band(raw, mask);
        self.b.ins().fcvt_from_sint(types::F64, kept)
    }

    fn bit_value(&mut self, value: ir::Value, width: ir::Value, mask: ir::Value) -> ir::Value {
        let whole = self.b.ins().fcvt_to_sint_sat(types::I64, value);
        let back = self.b.ins().fcvt_from_sint(types::F64, whole);
        let exact = self.b.ins().fcmp(FloatCC::Equal, back, value);
        let one = self.b.ins().iconst(types::I64, 1);
        let shift = self.b.ins().iadd_imm_s(width, -1);
        let half = self.b.ins().ishl(one, shift);
        let lowest = self.b.ins().ineg(half);
        let above = self.b.ins().icmp(IntCC::SignedGreaterThanOrEqual, whole, lowest);
        let below = self.b.ins().icmp(IntCC::SignedLessThanOrEqual, whole, mask);
        let inside = self.b.ins().band(above, below);
        let ok = self.b.ins().band(exact, inside);
        let zero = self.b.ins().f64const(0.0);
        self.guard(ok, FAULT_RANGE, 5, value, zero);
        self.b.ins().band(whole, mask)
    }

    fn integer_operand(&mut self, value: ir::Value, site: u32) -> ir::Value {
        if site >= 6 {
            let (low, high) = if site == 7 { (-9_223_372_036_854_775_808.0, 9_223_372_036_854_775_807.0) } else { (0.0, 18_446_744_073_709_551_615.0) };
            let floor = self.b.ins().floor(value);
            let whole = self.b.ins().fcmp(FloatCC::Equal, floor, value);
            let low_value = self.b.ins().f64const(low);
            let high_value = self.b.ins().f64const(high);
            let above = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, value, low_value);
            let below = self.b.ins().fcmp(FloatCC::LessThanOrEqual, value, high_value);
            let in_range = self.b.ins().band(above, below);
            let ok = self.b.ins().band(whole, in_range);
            let zero = self.b.ins().f64const(0.0);
            self.guard(ok, FAULT_RANGE, site, value, zero);
            return if site == 7 { self.b.ins().fcvt_to_sint_sat(types::I64, value) } else { self.b.ins().fcvt_to_uint_sat(types::I64, value) };
        }
        let (low, high) = bounds_of(site);
        let whole_value = self.b.ins().fcvt_to_sint_sat(types::I64, value);
        let back = self.b.ins().fcvt_from_sint(types::F64, whole_value);
        let whole = self.b.ins().fcmp(FloatCC::Equal, back, value);
        let above = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThanOrEqual, whole_value, low);
        let below = self.b.ins().icmp_imm_s(IntCC::SignedLessThanOrEqual, whole_value, high);
        let in_range = self.b.ins().band(above, below);
        let ok = self.b.ins().band(whole, in_range);
        let zero = self.b.ins().f64const(0.0);
        self.guard(ok, FAULT_RANGE, site, value, zero);
        self.b.ins().ireduce(int_type(site), whole_value)
    }

    fn integer_result(&mut self, raw: ir::Value, site: u32) -> ir::Value {
        if site >= 6 {
            let value = if site == 7 { self.b.ins().fcvt_from_sint(types::F64, raw) } else { self.b.ins().fcvt_from_uint(types::F64, raw) };
            let magnitude = self.b.ins().fabs(value);
            let limit = self.b.ins().f64const(EXACT_LIMIT);
            let ok = self.b.ins().fcmp(FloatCC::LessThanOrEqual, magnitude, limit);
            let zero = self.b.ins().f64const(0.0);
            self.guard(ok, FAULT_EXACT, site, zero, zero);
            return value;
        }
        let wide = if site % 2 == 1 { self.b.ins().sextend(types::I64, raw) } else { self.b.ins().uextend(types::I64, raw) };
        self.b.ins().fcvt_from_sint(types::F64, wide)
    }

    fn atomic(&mut self, operation: &str, args: &[ir::Value], texts: &[Option<Rc<str>>]) -> ir::Value {
        use cranelift_codegen::ir::AtomicRmwOp;
        let site = texts[2].as_deref().and_then(type_site).unwrap_or(0);
        let width = type_width(site);
        let narrow = if site >= 6 { types::I64 } else { int_type(site) };
        let pointer = self.address(args[0], args[1], width, site);
        let mask = self.b.ins().band_imm_s(pointer, width - 1);
        let aligned = self.b.ins().icmp_imm_s(IntCC::Equal, mask, 0);
        let bytes = self.b.ins().f64const(width as f64);
        let zero = self.b.ins().f64const(0.0);
        self.guard(aligned, FAULT_PLAIN, SITE_MISALIGNED, bytes, zero);
        let flags = MemFlagsData::new().with_notrap();
        match operation {
            "load" => {
                let raw = self.b.ins().atomic_load(narrow, flags, pointer);
                self.integer_result(raw, site)
            }
            "store" => {
                let value = self.integer_operand(args[3], site);
                self.b.ins().atomic_store(flags, value, pointer);
                self.b.ins().iconst(types::I8, 0)
            }
            "cas" => {
                let expected = self.integer_operand(args[3], site);
                let desired = self.integer_operand(args[4], site);
                let old = self.b.ins().atomic_cas(flags, pointer, expected, desired);
                self.integer_result(old, site)
            }
            other => {
                let operand = self.integer_operand(args[3], site);
                let op = match other {
                    "add" => AtomicRmwOp::Add,
                    "sub" => AtomicRmwOp::Sub,
                    "and" => AtomicRmwOp::And,
                    "or" => AtomicRmwOp::Or,
                    "xor" => AtomicRmwOp::Xor,
                    _ => AtomicRmwOp::Xchg,
                };
                let old = self.b.ins().atomic_rmw(narrow, flags, op, pointer, operand);
                self.integer_result(old, site)
            }
        }
    }

    fn calc(&mut self, item: &str, a: &[ir::Value]) -> ir::Value {
        match item {
            "pi" => self.b.ins().f64const(std::f64::consts::PI),
            "tau" => self.b.ins().f64const(std::f64::consts::TAU),
            "e" => self.b.ins().f64const(std::f64::consts::E),
            "infinity" => self.b.ins().f64const(f64::INFINITY),
            "nan" => self.b.ins().f64const(f64::NAN),
            "sqrt" => self.b.ins().sqrt(a[0]),
            "abs" => self.b.ins().fabs(a[0]),
            "floor" => self.b.ins().floor(a[0]),
            "ceil" => self.b.ins().ceil(a[0]),
            "trunc" => self.b.ins().trunc(a[0]),
            "fract" => {
                let whole = self.b.ins().trunc(a[0]);
                self.b.ins().fsub(a[0], whole)
            }
            "radians" => {
                let factor = self.b.ins().f64const(std::f64::consts::PI / 180.0);
                self.b.ins().fmul(a[0], factor)
            }
            "degrees" => {
                let factor = self.b.ins().f64const(180.0f64 / std::f64::consts::PI);
                self.b.ins().fmul(a[0], factor)
            }
            "is_nan" => self.b.ins().fcmp(FloatCC::Unordered, a[0], a[0]),
            "min" | "max" => {
                let direct = if item == "min" { self.b.ins().fmin(a[0], a[1]) } else { self.b.ins().fmax(a[0], a[1]) };
                let broken = self.b.ins().fcmp(FloatCC::Unordered, direct, direct);
                let first_nan = self.b.ins().fcmp(FloatCC::Unordered, a[0], a[0]);
                let rescue = self.b.ins().select(first_nan, a[1], a[0]);
                self.b.ins().select(broken, rescue, direct)
            }
            "log" => {
                let top = self.math("ln", &[a[0]]);
                let bottom = self.math("ln", &[a[1]]);
                self.b.ins().fdiv(top, bottom)
            }
            "clamp" => {
                let ordered = self.b.ins().fcmp(FloatCC::LessThanOrEqual, a[1], a[2]);
                self.guard(ordered, FAULT_PLAIN, SITE_CLAMP, a[1], a[2]);
                self.clamp(a[0], a[1], a[2])
            }
            "lerp" => {
                let span = self.b.ins().fsub(a[1], a[0]);
                let scaled = self.b.ins().fmul(span, a[2]);
                self.b.ins().fadd(a[0], scaled)
            }
            "inverse_lerp" => {
                let span = self.b.ins().fsub(a[1], a[0]);
                let moved = self.b.ins().fsub(a[2], a[0]);
                let ratio = self.b.ins().fdiv(moved, span);
                let same = self.b.ins().fcmp(FloatCC::Equal, a[0], a[1]);
                let zero = self.b.ins().f64const(0.0);
                self.b.ins().select(same, zero, ratio)
            }
            "smoothstep" => {
                let apart = self.b.ins().fcmp(FloatCC::NotEqual, a[0], a[1]);
                let zero = self.b.ins().f64const(0.0);
                self.guard(apart, FAULT_PLAIN, SITE_SMOOTHSTEP, zero, zero);
                let span = self.b.ins().fsub(a[1], a[0]);
                let moved = self.b.ins().fsub(a[2], a[0]);
                let ratio = self.b.ins().fdiv(moved, span);
                let one = self.b.ins().f64const(1.0);
                let t = self.clamp(ratio, zero, one);
                let two = self.b.ins().f64const(2.0);
                let three = self.b.ins().f64const(3.0);
                let twice = self.b.ins().fmul(two, t);
                let curve = self.b.ins().fsub(three, twice);
                let square = self.b.ins().fmul(t, t);
                self.b.ins().fmul(square, curve)
            }
            other => {
                let args: Vec<ir::Value> = a.to_vec();
                self.math(other, &args)
            }
        }
    }

    fn clamp(&mut self, value: ir::Value, low: ir::Value, high: ir::Value) -> ir::Value {
        let below = self.b.ins().fcmp(FloatCC::LessThan, value, low);
        let raised = self.b.ins().select(below, low, value);
        let above = self.b.ins().fcmp(FloatCC::GreaterThan, raised, high);
        self.b.ins().select(above, high, raised)
    }

    fn zero_divisor_check(&mut self, divisor: ir::Value) {
        let zero = self.b.ins().f64const(0.0);
        let is_zero = self.b.ins().fcmp(FloatCC::Equal, divisor, zero);
        let fault = self.b.create_block();
        let next = self.b.create_block();
        self.b.set_cold_block(fault);
        self.b.ins().brif(is_zero, fault, &[], next, &[]);
        self.b.switch_to_block(fault);
        self.raise(FAULT_DIVISION, 0, zero, zero);
        self.b.switch_to_block(next);
    }

    fn broadcast(&mut self, value: ir::Value) -> ir::Value {
        let narrow = self.b.ins().fdemote(types::F32, value);
        self.b.ins().splat(types::F32X4, narrow)
    }

    fn slot8(&mut self) -> ir::Value {
        let slot = self.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 32, 4));
        self.b.ins().stack_addr(types::I64, slot, 0)
    }

    fn pack8(&mut self, low: ir::Value, high: ir::Value) -> ir::Value {
        let pointer = self.slot8();
        self.b.ins().store(vector_flags(), low, pointer, 0);
        self.b.ins().store(vector_flags(), high, pointer, 16);
        pointer
    }

    fn halves(&mut self, pointer: ir::Value) -> (ir::Value, ir::Value) {
        let low = self.b.ins().load(types::F32X4, vector_flags(), pointer, 0);
        let high = self.b.ins().load(types::F32X4, vector_flags(), pointer, 16);
        (low, high)
    }

    fn copy8(&mut self, target: ir::Value, source: ir::Value) {
        let (low, high) = self.halves(source);
        self.b.ins().store(vector_flags(), low, target, 0);
        self.b.ins().store(vector_flags(), high, target, 16);
    }

    fn fresh8(&mut self, source: ir::Value) -> ir::Value {
        let (low, high) = self.halves(source);
        self.pack8(low, high)
    }

    fn binary8(&mut self, op: BinOp, a: ir::Value, b: ir::Value, ta: T, tb: T) -> ir::Value {
        let (a_low, a_high) = if ta == T::Num {
            let lane = self.broadcast(a);
            (lane, lane)
        } else {
            self.halves(a)
        };
        let (b_low, b_high) = if tb == T::Num {
            let lane = self.broadcast(b);
            (lane, lane)
        } else {
            self.halves(b)
        };
        let low = self.vector_binary(op, a_low, b_low, T::F32x4, T::F32x4);
        let high = self.vector_binary(op, a_high, b_high, T::F32x4, T::F32x4);
        self.pack8(low, high)
    }

    fn simd8(&mut self, item: &str, args: &[ir::Value], tys: &[T]) -> ir::Value {
        match item {
            "f32x8" => self.pack8(args[0], args[1]),
            "splat_f32x8" => {
                let lane = self.broadcast(args[0]);
                self.pack8(lane, lane)
            }
            "low" => self.halves(args[0]).0,
            "high" => self.halves(args[0]).1,
            "load_f32x8" => {
                let pointer = self.address(args[0], args[1], 32, SITE_LOAD_F32X8);
                let (low, high) = self.halves(pointer);
                self.pack8(low, high)
            }
            "store" => {
                let pointer = self.address(args[0], args[1], 32, SITE_STORE_VECTOR8);
                let (low, high) = self.halves(args[2]);
                self.b.ins().store(vector_flags(), low, pointer, 0);
                self.b.ins().store(vector_flags(), high, pointer, 16);
                self.b.ins().iconst(types::I8, 0)
            }
            "sum" => {
                let (low, high) = self.halves(args[0]);
                let low = self.tree_sum(low);
                let high = self.tree_sum(high);
                self.b.ins().fadd(low, high)
            }
            "min" | "max" => {
                let (a_low, a_high) = self.halves(args[0]);
                let (b_low, b_high) = self.halves(args[1]);
                let (low, high) = if item == "min" {
                    (self.b.ins().fmin(a_low, b_low), self.b.ins().fmin(a_high, b_high))
                } else {
                    (self.b.ins().fmax(a_low, b_low), self.b.ins().fmax(a_high, b_high))
                };
                self.pack8(low, high)
            }
            _ => {
                let (low, high) = self.halves(args[0]);
                let low = self.b.ins().fabs(low);
                let high = self.b.ins().fabs(high);
                let _ = tys;
                self.pack8(low, high)
            }
        }
    }

    fn vector_binary(&mut self, op: BinOp, a: ir::Value, b: ir::Value, ta: T, tb: T) -> ir::Value {
        let a = if ta == T::Num { self.broadcast(a) } else { a };
        let b = if tb == T::Num { self.broadcast(b) } else { b };
        match (op, ta == T::I32x4) {
            (BinOp::Add, false) => self.b.ins().fadd(a, b),
            (BinOp::Sub, false) => self.b.ins().fsub(a, b),
            (BinOp::Mul, false) => self.b.ins().fmul(a, b),
            (BinOp::Div, _) => self.b.ins().fdiv(a, b),
            (BinOp::Add, true) => self.b.ins().iadd(a, b),
            (BinOp::Sub, true) => self.b.ins().isub(a, b),
            _ => self.b.ins().imul(a, b),
        }
    }

    fn binary(&mut self, op: BinOp, a: ir::Value, b: ir::Value, ty: T, other: T) -> ir::Value {
        if ty == T::F32x8 || other == T::F32x8 {
            return self.binary8(op, a, b, ty, other);
        }
        if ty.is_vector() || other.is_vector() {
            return self.vector_binary(op, a, b, ty, other);
        }
        match (op, ty) {
            (BinOp::Add, _) => self.b.ins().fadd(a, b),
            (BinOp::Sub, _) => self.b.ins().fsub(a, b),
            (BinOp::Mul, _) => self.b.ins().fmul(a, b),
            (BinOp::Div, _) => {
                self.zero_divisor_check(b);
                self.b.ins().fdiv(a, b)
            }
            (BinOp::FloorDiv, _) => {
                self.zero_divisor_check(b);
                let quotient = self.b.ins().fdiv(a, b);
                self.b.ins().floor(quotient)
            }
            (BinOp::Mod, _) => {
                self.zero_divisor_check(b);
                self.math("fmod", &[a, b])
            }
            (BinOp::Pow, _) => {
                self.math("pow", &[a, b])
            }
            (BinOp::Lt, _) => self.b.ins().fcmp(FloatCC::LessThan, a, b),
            (BinOp::Gt, _) => self.b.ins().fcmp(FloatCC::GreaterThan, a, b),
            (BinOp::Le, _) => self.b.ins().fcmp(FloatCC::LessThanOrEqual, a, b),
            (BinOp::Ge, _) => self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, a, b),
            (BinOp::Eq, T::Num) => self.b.ins().fcmp(FloatCC::Equal, a, b),
            (BinOp::Ne, T::Num) => self.b.ins().fcmp(FloatCC::NotEqual, a, b),
            (BinOp::Eq, T::Bool) => self.b.ins().icmp(IntCC::Equal, a, b),
            (BinOp::Ne, T::Bool) => self.b.ins().icmp(IntCC::NotEqual, a, b),
            (BinOp::And, _) => self.b.ins().band(a, b),
            _ => self.b.ins().bor(a, b),
        }
    }
}

fn type_site(name: &str) -> Option<u32> {
    TYPE_NAMES.iter().position(|known| *known == name).map(|site| site as u32)
}

fn is_big(order: &Option<Rc<str>>) -> bool {
    match order.as_deref() {
        Some("big") => true,
        Some("native") => cfg!(target_endian = "big"),
        _ => false,
    }
}

fn type_width(site: u32) -> i64 {
    match site {
        0 | 1 => 1,
        2 | 3 => 2,
        4 | 5 | 8 => 4,
        _ => 8,
    }
}

fn int_type(site: u32) -> ir::Type {
    match site {
        0 | 1 => types::I8,
        2 | 3 => types::I16,
        4 | 5 => types::I32,
        _ => types::I64,
    }
}

fn bounds_of(site: u32) -> (i64, i64) {
    let bits = type_width(site) * 8;
    if site % 2 == 1 { (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1) } else { (0, (1i64 << bits) - 1) }
}

pub(crate) fn zero_of(b: &mut FunctionBuilder, ty: T) -> ir::Value {
    match ty {
        T::Block | T::Val => b.ins().iconst(types::I64, 0),
        T::F32x8 => {
            let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 32, 4));
            let zero = b.ins().f32const(0.0);
            let lanes = b.ins().splat(types::F32X4, zero);
            let pointer = b.ins().stack_addr(types::I64, slot, 0);
            b.ins().store(vector_flags(), lanes, pointer, 0);
            b.ins().store(vector_flags(), lanes, pointer, 16);
            pointer
        }
        T::Text | T::Unit => b.ins().iconst(types::I8, 0),
        T::Num => b.ins().f64const(0.0),
        T::Bool => b.ins().iconst(types::I8, 0),
        T::F32x4 => {
            let zero = b.ins().f32const(0.0);
            b.ins().splat(types::F32X4, zero)
        }
        T::I32x4 => {
            let zero = b.ins().iconst(types::I32, 0);
            b.ins().splat(types::I32X4, zero)
        }
    }
}

fn vector_flags() -> MemFlagsData {
    MemFlagsData::new().with_endianness(ir::Endianness::Little)
}

impl Emit<'_> {
    fn build(&mut self, ty: ir::Type, lanes: [ir::Value; 4]) -> ir::Value {
        let mut vector = self.b.ins().splat(ty, lanes[0]);
        for (index, lane) in lanes.iter().enumerate().skip(1) {
            vector = self.b.ins().insertlane(vector, *lane, index as u8);
        }
        vector
    }

    fn lane_f64(&mut self, vector: ir::Value, ty: T, index: u8) -> ir::Value {
        let lane = self.b.ins().extractlane(vector, index);
        match ty {
            T::I32x4 => self.b.ins().fcvt_from_sint(types::F64, lane),
            _ => self.b.ins().fpromote(types::F64, lane),
        }
    }

    fn tree_sum(&mut self, vector: ir::Value) -> ir::Value {
        let lanes: Vec<ir::Value> = (0..4).map(|index| self.b.ins().extractlane(vector, index)).collect();
        let low = self.b.ins().fadd(lanes[0], lanes[1]);
        let high = self.b.ins().fadd(lanes[2], lanes[3]);
        let total = self.b.ins().fadd(low, high);
        self.b.ins().fpromote(types::F64, total)
    }

    fn simd(&mut self, item: &str, args: &[ir::Value], tys: &[T], consts: &[Option<f64>]) -> ir::Value {
        let float = tys.first().copied() != Some(T::I32x4);
        match item {
            "f32x4" => {
                let lanes: Vec<ir::Value> = args.iter().map(|value| self.b.ins().fdemote(types::F32, *value)).collect();
                self.build(types::F32X4, [lanes[0], lanes[1], lanes[2], lanes[3]])
            }
            "splat_f32x4" => self.broadcast(args[0]),
            "i32x4" => {
                let lanes: Vec<ir::Value> =
                    consts.iter().map(|value| self.b.ins().iconst(types::I32, i64::from(whole_const(*value).unwrap_or(0)))).collect();
                self.build(types::I32X4, [lanes[0], lanes[1], lanes[2], lanes[3]])
            }
            "splat_i32x4" => {
                let lane = self.b.ins().iconst(types::I32, i64::from(whole_const(consts[0]).unwrap_or(0)));
                self.b.ins().splat(types::I32X4, lane)
            }
            "lane" => self.lane_f64(args[0], tys[0], lane_const(consts[1], 4).unwrap_or(0)),
            "with_lane" => {
                let index = lane_const(consts[1], 4).unwrap_or(0);
                let lane = if float {
                    self.b.ins().fdemote(types::F32, args[2])
                } else {
                    self.b.ins().iconst(types::I32, i64::from(whole_const(consts[2]).unwrap_or(0)))
                };
                self.b.ins().insertlane(args[0], lane, index)
            }
            "sum" if float => self.tree_sum(args[0]),
            "sum" => {
                let mut total = self.lane_f64(args[0], T::I32x4, 0);
                for index in 1..4 {
                    let lane = self.lane_f64(args[0], T::I32x4, index);
                    total = self.b.ins().fadd(total, lane);
                }
                total
            }
            "dot" => {
                let product = self.b.ins().fmul(args[0], args[1]);
                self.tree_sum(product)
            }
            "min" if float => self.b.ins().fmin(args[0], args[1]),
            "max" if float => self.b.ins().fmax(args[0], args[1]),
            "min" => self.b.ins().smin(args[0], args[1]),
            "max" => self.b.ins().smax(args[0], args[1]),
            "abs" if float => self.b.ins().fabs(args[0]),
            "abs" => self.b.ins().iabs(args[0]),
            "sqrt" => self.b.ins().sqrt(args[0]),
            "lt" | "le" | "gt" | "ge" | "eq" => {
                if float {
                    let cc = match item {
                        "lt" => FloatCC::LessThan,
                        "le" => FloatCC::LessThanOrEqual,
                        "gt" => FloatCC::GreaterThan,
                        "ge" => FloatCC::GreaterThanOrEqual,
                        _ => FloatCC::Equal,
                    };
                    self.b.ins().fcmp(cc, args[0], args[1])
                } else {
                    let cc = match item {
                        "lt" => IntCC::SignedLessThan,
                        "le" => IntCC::SignedLessThanOrEqual,
                        "gt" => IntCC::SignedGreaterThan,
                        "ge" => IntCC::SignedGreaterThanOrEqual,
                        _ => IntCC::Equal,
                    };
                    self.b.ins().icmp(cc, args[0], args[1])
                }
            }
            "select" => {
                if tys[1] == T::I32x4 {
                    self.b.ins().bitselect(args[0], args[1], args[2])
                } else {
                    let yes = self.b.ins().bitcast(types::I32X4, vector_flags(), args[1]);
                    let no = self.b.ins().bitcast(types::I32X4, vector_flags(), args[2]);
                    let picked = self.b.ins().bitselect(args[0], yes, no);
                    self.b.ins().bitcast(types::F32X4, vector_flags(), picked)
                }
            }
            "shuffle" => {
                let mask = consts[1].unwrap_or(0.0) as u32;
                let mut bytes = Vec::with_capacity(16);
                for lane in 0..4 {
                    let pick = (mask >> (2 * lane)) & 3;
                    for byte in 0..4 {
                        bytes.push((pick * 4 + byte) as u8);
                    }
                }
                let immediate = self.b.func.dfg.immediates.push(ir::ConstantData::from(&bytes[..]));
                let ty = args[0];
                let narrow = self.b.ins().bitcast(types::I8X16, vector_flags(), ty);
                let moved = self.b.ins().shuffle(narrow, narrow, immediate);
                let target = if float { types::F32X4 } else { types::I32X4 };
                self.b.ins().bitcast(target, vector_flags(), moved)
            }
            "load_f32x4" | "load_i32x4" => {
                let site = if item == "load_f32x4" { SITE_LOAD_F32X4 } else { SITE_LOAD_I32X4 };
                let pointer = self.address(args[0], args[1], 16, site);
                let ty = if item == "load_f32x4" { types::F32X4 } else { types::I32X4 };
                self.b.ins().load(ty, vector_flags(), pointer, 0)
            }
            "store" => {
                let pointer = self.address(args[0], args[1], 16, SITE_STORE_VECTOR);
                self.b.ins().store(vector_flags(), args[2], pointer, 0);
                self.b.ins().iconst(types::I8, 0)
            }
            "to_f32x4" => self.b.ins().fcvt_from_sint(types::F32X4, args[0]),
            "to_i32x4" => self.b.ins().fcvt_to_sint_sat(types::I32X4, args[0]),
            "band" => self.b.ins().band(args[0], args[1]),
            "bor" => self.b.ins().bor(args[0], args[1]),
            "bxor" => self.b.ins().bxor(args[0], args[1]),
            "shl" => {
                let bits = self.b.ins().iconst(types::I32, consts[1].unwrap_or(0.0) as i64);
                self.b.ins().ishl(args[0], bits)
            }
            _ => {
                let bits = self.b.ins().iconst(types::I32, consts[1].unwrap_or(0.0) as i64);
                self.b.ins().sshr(args[0], bits)
            }
        }
    }
}

pub(crate) fn signature(module: &impl Module, sig: &Sig) -> Signature {
    let mut signature = module.make_signature();
    signature.params.push(AbiParam::new(types::I64));
    for param in &sig.params {
        signature.params.push(AbiParam::new(param.clif()));
    }
    if sig.ret == T::F32x8 {
        signature.params.push(AbiParam::new(types::I64));
    }
    signature.returns.push(AbiParam::new(sig.ret.clif()));
    signature
}

fn typed_native(name: &str, tys: &[T], consts: &[Option<f64>], texts: &[Option<Rc<str>>]) -> Result<T, String> {
    if let Some(item) = name.strip_prefix("simd::") {
        native_type(item, tys, consts)
    } else if let Some(item) = name.strip_prefix("raw::") {
        raw_type(item, tys, texts)
    } else if let Some(item) = name.strip_prefix("calc::") {
        calc_type(item, tys)
    } else if name == "asm::inline" {
        if !FREESTANDING.with(|flag| flag.get()) {
            return Err("`asm::inline` runs machine code and exists only in freestanding builds".into());
        }
        match (tys, texts.first().cloned().flatten()) {
            ([T::Text], Some(source)) => crate::asm::assemble(&source).map(|_| T::Unit).map_err(|error| format!("`asm::inline`: {error}")),
            _ => Err("`asm::inline` needs a literal assembly string".into()),
        }
    } else if name == "asm::text" {
        Err("`asm::text` is only the body of a `@naked` function".into())
    } else if let Some(item) = name.strip_prefix("asm::") {
        asm_type(item, tys)
    } else {
        Err(format!("calls `{name}`, which is not compiled"))
    }
}

pub(crate) fn inline_symbol(source: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in source.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("fabric_inline_{hash:016x}")
}

pub(crate) const ASM: &[(&str, usize, bool)] = &[
    ("cli", 0, false), ("int3", 0, false), ("sti", 0, false), ("hlt", 0, false), ("pause", 0, false), ("fence", 0, false),
    ("inb", 1, true), ("inw", 1, true), ("inl", 1, true),
    ("outb", 2, false), ("outw", 2, false), ("outl", 2, false),
    ("read_cr0", 0, true), ("read_cr2", 0, true), ("read_cr3", 0, true), ("read_cr4", 0, true),
    ("write_cr0", 1, false), ("write_cr3", 1, false), ("write_cr4", 1, false),
    ("invlpg", 1, false), ("lgdt", 1, false), ("lidt", 1, false), ("ltr", 1, false),
    ("rdmsr", 1, true), ("wrmsr", 2, false), ("rdtsc", 0, true),
    ("set_segments", 2, false), ("isr_stub", 1, true), ("boot_info", 0, true),
    ("sfence", 0, false), ("lfence", 0, false), ("read_rsp", 0, true), ("read_rflags", 0, true),
    ("cpuid_eax", 2, true), ("cpuid_ebx", 2, true), ("cpuid_ecx", 2, true), ("cpuid_edx", 2, true),
    ("read_fs_base", 0, true), ("read_gs_base", 0, true), ("write_fs_base", 1, false), ("write_gs_base", 1, false), ("swapgs", 0, false),
];

fn asm_type(item: &str, args: &[T]) -> Result<T, String> {
    if !FREESTANDING.with(|flag| flag.get()) {
        return Err(format!("`asm::{item}` runs privileged instructions and exists only in freestanding builds"));
    }
    let Some((_, arity, returns)) = ASM.iter().find(|(name, _, _)| *name == item) else {
        return Err(format!("`asm::{item}` is not an intrinsic"));
    };
    if args.len() != *arity || args.iter().any(|ty| *ty != T::Num) {
        return Err(format!("`asm::{item}` takes {arity} number(s)"));
    }
    Ok(if *returns { T::Num } else { T::Unit })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn define<M: Module>(
    module: &mut M,
    builder_ctx: &mut FunctionBuilderContext,
    function: &Function,
    plan: &Plan,
    sig: &Sig,
    ids: &HashMap<Name, FuncId>,
    sigs: &Rc<HashMap<Name, Sig>>,
    helpers: &[(&'static str, FuncId)],
    runtime: &[(&'static str, FuncId)],
    externs: &[(&'static str, FuncId)],
    cells: &Rc<HashMap<Name, (usize, T)>>,
    tables: &Rc<RefCell<Tables>>,
    findex: u32,
    id: FuncId,
) -> Result<(), String> {
    let config = module.target_config();
    let mut context = module.make_context();
    context.func.signature = signature(module, sig);
    let mut callee_order: Vec<(&Name, &FuncId)> = ids.iter().collect();
    callee_order.sort_by(|a, b| a.0.cmp(b.0));
    let callee_refs: HashMap<Name, ir::FuncRef> =
        callee_order.into_iter().map(|(name, callee)| (name.clone(), module.declare_func_in_func(*callee, &mut context.func))).collect();
    let math: HashMap<&'static str, ir::FuncRef> =
        helpers.iter().map(|(name, id)| (*name, module.declare_func_in_func(*id, &mut context.func))).collect();
    let asm: HashMap<&'static str, ir::FuncRef> =
        externs.iter().map(|(name, id)| (*name, module.declare_func_in_func(*id, &mut context.func))).collect();
    let rt: HashMap<&'static str, ir::FuncRef> =
        runtime.iter().map(|(name, id)| (*name, module.declare_func_in_func(*id, &mut context.func))).collect();

    {
        let mut b = FunctionBuilder::new(&mut context.func, builder_ctx);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let params: Vec<ir::Value> = b.block_params(entry).to_vec();
        let ctx_ptr = params[0];

        let vars: Vec<Variable> = plan.vars.iter().map(|(_, ty)| b.declare_var(ty.clif())).collect();
        for (index, (var, (_, ty))) in vars.iter().zip(&plan.vars).enumerate() {
            let initial = if index < sig.params.len() {
                if *ty == T::F32x8 {
                    let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 32, 4));
                    let own = b.ins().stack_addr(types::I64, slot, 0);
                    let low = b.ins().load(types::F32X4, vector_flags(), params[1 + index], 0);
                    let high = b.ins().load(types::F32X4, vector_flags(), params[1 + index], 16);
                    b.ins().store(vector_flags(), low, own, 0);
                    b.ins().store(vector_flags(), high, own, 16);
                    own
                } else {
                    params[1 + index]
                }
            } else {
                zero_of(&mut b, *ty)
            };
            b.def_var(*var, initial);
        }
        let owned: Vec<Variable> = vars.iter().zip(&plan.vars).filter(|(_, (_, ty))| *ty == T::Val).map(|(var, _)| *var).collect();

        let exit = b.create_block();
        let depth = b.ins().load(types::I32, MemFlagsData::trusted(), ctx_ptr, DEPTH_OFFSET);
        let limit = b.ins().load(types::I32, MemFlagsData::trusted(), ctx_ptr, LIMIT_OFFSET);
        let too_deep = b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, depth, limit);
        let recursion = b.create_block();
        let body = b.create_block();
        b.ins().brif(too_deep, recursion, &[], body, &[]);
        b.switch_to_block(body);
        let next_depth = b.ins().iadd_imm_s(depth, 1);
        b.ins().store(MemFlagsData::trusted(), next_depth, ctx_ptr, DEPTH_OFFSET);

        let ctx_for_faults = ctx_ptr;
        let mut emit = Emit {
            config,
            findex,
            pc: 0,
            b,
            ctx_ptr,
            faults: Faults { recursion: Some(recursion), exit },
            math,
            rt,
            asm,
            cells: cells.clone(),
            dest: if sig.ret == T::F32x8 { Some(params[1 + sig.params.len()]) } else { None },
            tables: tables.clone(),
            fault_to: exit,
            body_depth: next_depth,
            entry_depth: depth,
            owned,
            function: function.name.clone(),
            sigs: sigs.clone(),
        };

        let code = &function.code;
        let mut leaders: HashSet<usize> = HashSet::new();
        let mut stubs: HashMap<usize, ir::Block> = HashMap::new();
        for (pc, op) in code.iter().enumerate() {
            if plan.states[pc].is_none() {
                continue;
            }
            match op {
                Op::Jump(target) => {
                    leaders.insert(*target);
                }
                Op::JumpFalse(target) | Op::SkipFalse(target) => {
                    leaders.insert(*target);
                    leaders.insert(pc + 1);
                }
                Op::TryBegin(target) => {
                    leaders.insert(*target);
                    stubs.insert(*target, emit.b.create_block());
                }
                _ => {}
            }
        }
        let mut blocks: HashMap<usize, ir::Block> = HashMap::new();
        let mut ordered_leaders: Vec<usize> = leaders.iter().copied().collect();
        ordered_leaders.sort_unstable();
        for pc in &ordered_leaders {
            let block = emit.b.create_block();
            if let Some(state) = &plan.states[*pc] {
                for ty in &state.stack {
                    emit.b.append_block_param(block, ty.clif());
                }
            }
            blocks.insert(*pc, block);
        }
        let mut try_stacks: HashMap<usize, Vec<ir::Value>> = HashMap::new();

        let mut stack: Vec<ir::Value> = Vec::new();
        let mut terminated = false;
        for (pc, op) in code.iter().enumerate() {
            let Some(state) = &plan.states[pc] else {
                continue;
            };
            if let Some(block) = blocks.get(&pc) {
                if !terminated {
                    emit.b.ins().jump(*block, &block_args(&stack));
                }
                emit.b.switch_to_block(*block);
                stack = emit.b.block_params(*block).to_vec();
                terminated = false;
            }
            debug_assert!(!terminated);
            debug_assert_eq!(stack.len(), state.stack.len());
            emit.pc = pc as u32;
            emit.fault_to = match state.handlers.last() {
                Some(handler) => stubs[handler],
                None => exit,
            };
            let depth_now = state.stack.len();
            let top_ty = |from_top: usize| state.stack[depth_now - 1 - from_top];
            let top_text = |from_top: usize| state.texts[depth_now - 1 - from_top].clone();
            match op {
                Op::Const(Value::Num(n)) => stack.push(emit.b.ins().f64const(*n)),
                Op::Const(Value::Bool(flag)) => stack.push(emit.b.ins().iconst(types::I8, i64::from(*flag))),
                Op::Const(Value::Text(_) | Value::Nil) => stack.push(emit.b.ins().iconst(types::I8, 0)),
                Op::Const(other) => {
                    let handle = emit.constant(other.clone());
                    stack.push(handle);
                }
                Op::Permute(order) => {
                    let split = stack.len() - order.len();
                    let taken: Vec<ir::Value> = stack.split_off(split);
                    for slot in order {
                        stack.push(taken[*slot]);
                    }
                }
                Op::Dup => {
                    let top = *stack.last().ok_or("stack underflow")?;
                    let copy = if top_ty(0) == T::Val { emit.rt("h_clone", &[top]) } else { top };
                    stack.push(copy);
                }
                Op::Load(Scope::Global, name) => {
                    let value = emit.cell_load(name);
                    let value = if emit.cells[name].1 == T::Val { emit.rt("h_clone", &[value]) } else { value };
                    stack.push(value);
                }
                Op::Store(Scope::Global, name, _) => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let (index, ty) = emit.cells[name];
                    if ty == T::Val {
                        let handle = emit.boxed(value, top_ty(0), top_text(0).as_ref());
                        let cell = emit.word(index as u32);
                        emit.rt("h_check_global", &[handle, cell]);
                        emit.check_fault(false);
                        let old = emit.cell_load(name);
                        emit.rt("h_drop", &[old]);
                        emit.cell_store(name, handle);
                    } else {
                        emit.cell_store(name, value);
                    }
                }
                Op::IncDec(Scope::Global, name, delta, keep) => {
                    let old = emit.cell_load(name);
                    let step = emit.b.ins().f64const(f64::from(*delta));
                    let new = emit.b.ins().fadd(old, step);
                    emit.cell_store(name, new);
                    match keep {
                        Keep::Nothing => {}
                        Keep::Old => stack.push(old),
                        Keep::New => stack.push(new),
                    }
                }
                Op::Compound(Scope::Global, name, binary) => {
                    let rhs = stack.pop().ok_or("stack underflow")?;
                    let operand = top_ty(0);
                    let (index, own) = emit.cells[name];
                    if own == T::Val {
                        let current = emit.cell_load(name);
                        let copy = emit.rt("h_clone", &[current]);
                        let right = emit.boxed(rhs, operand, top_text(0).as_ref());
                        let op_index = emit.tables.borrow_mut().binop(*binary);
                        let op_word = emit.word(op_index);
                        let result = emit.rt("h_binary", &[op_word, copy, right]);
                        emit.check_fault(false);
                        let cell = emit.word(index as u32);
                        emit.rt("h_check_global", &[result, cell]);
                        emit.check_fault(false);
                        let old = emit.cell_load(name);
                        emit.rt("h_drop", &[old]);
                        emit.cell_store(name, result);
                    } else {
                        let old = emit.cell_load(name);
                        let result = emit.binary(*binary, old, rhs, own, operand);
                        emit.cell_store(name, result);
                    }
                }
                Op::Load(_, name) => {
                    let index = plan.vars.iter().position(|(known, _)| known == name).ok_or("unknown variable")?;
                    let current = emit.b.use_var(vars[index]);
                    stack.push(match plan.vars[index].1 {
                        T::F32x8 => emit.fresh8(current),
                        T::Val => emit.rt("h_clone", &[current]),
                        _ => current,
                    });
                }
                Op::Move(_, name) => {
                    let index = plan.vars.iter().position(|(known, _)| known == name).ok_or("unknown variable")?;
                    let current = emit.b.use_var(vars[index]);
                    match plan.vars[index].1 {
                        T::F32x8 => {
                            let copy = emit.fresh8(current);
                            stack.push(copy);
                        }
                        T::Val => {
                            stack.push(current);
                            let cleared = emit.b.ins().iconst(types::I64, 0);
                            emit.b.def_var(vars[index], cleared);
                        }
                        _ => stack.push(current),
                    }
                }
                Op::Store(_, name, _) => {
                    let index = plan.vars.iter().position(|(known, _)| known == name).ok_or("unknown variable")?;
                    let value = stack.pop().ok_or("stack underflow")?;
                    let given = top_ty(0);
                    let var_ty = plan.vars[index].1;
                    if var_ty == T::Val {
                        let handle = emit.boxed(value, given, top_text(0).as_ref());
                        if let Some(ty) = plan.declared[index] {
                            if ty != Ty::Any {
                                let site = emit.tables.borrow_mut().site(Site::Store { name: name.clone(), ty });
                                let site = emit.word(site);
                                emit.rt("h_check", &[handle, site]);
                                emit.check_fault(false);
                            }
                        }
                        let old = emit.b.use_var(vars[index]);
                        emit.rt("h_drop", &[old]);
                        emit.b.def_var(vars[index], handle);
                    } else if given == T::Val {
                        let ty = plan.declared[index].unwrap_or(Ty::Num);
                        let site = emit.tables.borrow_mut().site(Site::Store { name: name.clone(), ty });
                        let site = emit.word(site);
                        let unboxed = if var_ty == T::Bool {
                            let flag = emit.rt("h_unbox_bool", &[value, site]);
                            emit.check_fault(false);
                            emit.b.ins().ireduce(types::I8, flag)
                        } else {
                            let number = emit.rt("h_unbox_num", &[value, site]);
                            emit.check_fault(false);
                            number
                        };
                        emit.b.def_var(vars[index], unboxed);
                    } else if var_ty == T::F32x8 {
                        let target = emit.b.use_var(vars[index]);
                        emit.copy8(target, value);
                    } else {
                        emit.b.def_var(vars[index], value);
                    }
                }
                Op::IncDec(_, name, delta, keep) => {
                    let index = plan.vars.iter().position(|(known, _)| known == name).ok_or("unknown variable")?;
                    let old = emit.b.use_var(vars[index]);
                    let step = emit.b.ins().f64const(f64::from(*delta));
                    let new = emit.b.ins().fadd(old, step);
                    emit.b.def_var(vars[index], new);
                    match keep {
                        Keep::Nothing => {}
                        Keep::Old => stack.push(old),
                        Keep::New => stack.push(new),
                    }
                }
                Op::Compound(_, name, binary) => {
                    let index = plan.vars.iter().position(|(known, _)| known == name).ok_or("unknown variable")?;
                    let rhs = stack.pop().ok_or("stack underflow")?;
                    let operand = top_ty(0);
                    let var_ty = plan.vars[index].1;
                    if var_ty == T::Val {
                        let current = emit.b.use_var(vars[index]);
                        let copy = emit.rt("h_clone", &[current]);
                        let right = emit.boxed(rhs, operand, top_text(0).as_ref());
                        let op_index = emit.tables.borrow_mut().binop(*binary);
                        let op_word = emit.word(op_index);
                        let result = emit.rt("h_binary", &[op_word, copy, right]);
                        emit.check_fault(false);
                        if let Some(ty) = plan.declared[index] {
                            if ty != Ty::Any {
                                let site = emit.tables.borrow_mut().site(Site::Store { name: name.clone(), ty });
                                let site = emit.word(site);
                                emit.rt("h_check", &[result, site]);
                                emit.check_fault(false);
                            }
                        }
                        emit.rt("h_drop", &[current]);
                        emit.b.def_var(vars[index], result);
                    } else {
                        let old = emit.b.use_var(vars[index]);
                        let result = emit.binary(*binary, old, rhs, var_ty, operand);
                        if var_ty == T::F32x8 {
                            emit.copy8(old, result);
                        } else {
                            emit.b.def_var(vars[index], result);
                        }
                    }
                }
                Op::Binary(binary) => {
                    let right = stack.pop().ok_or("stack underflow")?;
                    let left = stack.pop().ok_or("stack underflow")?;
                    let right_ty = top_ty(0);
                    let left_ty = top_ty(1);
                    if binary_type(*binary, left_ty, right_ty).is_ok() {
                        let result = emit.binary(*binary, left, right, left_ty, right_ty);
                        stack.push(result);
                    } else {
                        let a = emit.boxed(left, left_ty, top_text(1).as_ref());
                        let b = emit.boxed(right, right_ty, top_text(0).as_ref());
                        let op_index = emit.tables.borrow_mut().binop(*binary);
                        let op_word = emit.word(op_index);
                        let result = emit.rt("h_binary", &[op_word, a, b]);
                        emit.check_fault(false);
                        stack.push(result);
                    }
                }
                Op::Neg => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let ty = top_ty(0);
                    if matches!(ty, T::Num | T::F32x4 | T::I32x4) {
                        let negated = if ty == T::I32x4 { emit.b.ins().ineg(value) } else { emit.b.ins().fneg(value) };
                        stack.push(negated);
                    } else {
                        let handle = emit.boxed(value, ty, top_text(0).as_ref());
                        let result = emit.rt("h_neg", &[handle]);
                        emit.check_fault(false);
                        stack.push(result);
                    }
                }
                Op::Not => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let flag = if top_ty(0) == T::Bool { value } else { emit.truth(value, top_ty(0), top_text(0).as_ref()) };
                    stack.push(emit.b.ins().bxor_imm_s(flag, 1));
                }
                Op::AssertBool => {
                    if top_ty(0) != T::Bool {
                        let value = stack.pop().ok_or("stack underflow")?;
                        let flag = emit.truth(value, top_ty(0), top_text(0).as_ref());
                        stack.push(flag);
                    }
                }
                Op::Jump(target) => {
                    emit.b.ins().jump(blocks[target], &block_args(&stack));
                    terminated = true;
                }
                Op::JumpFalse(target) => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let condition = if top_ty(0) == T::Bool { value } else { emit.truth(value, top_ty(0), top_text(0).as_ref()) };
                    let args = block_args(&stack);
                    emit.b.ins().brif(condition, blocks[&(pc + 1)], &args, blocks[target], &args);
                    terminated = true;
                }
                Op::SkipFalse(target) => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    match top_ty(0) {
                        T::Bool => {
                            let args = block_args(&stack);
                            emit.b.ins().brif(value, blocks[&(pc + 1)], &args, blocks[target], &args);
                            terminated = true;
                        }
                        T::Val => {
                            let flag = emit.rt("h_is_false", &[value]);
                            let flag = emit.b.ins().ireduce(types::I8, flag);
                            let args = block_args(&stack);
                            emit.b.ins().brif(flag, blocks[target], &args, blocks[&(pc + 1)], &args);
                            terminated = true;
                        }
                        _ => {}
                    }
                }
                Op::Call(name, count) => {
                    let callee = sigs[name].clone();
                    let split = stack.len() - count;
                    let arguments: Vec<ir::Value> = stack.split_off(split);
                    if callee.external.is_some() {
                        let mut converted = Vec::with_capacity(*count);
                        for index in usize::from(callee.indirect)..*count {
                            let given = state.stack[state.stack.len() - count + index];
                            converted.push(to_c(&mut emit.b, arguments[index], given, callee.c_param(index)));
                        }
                        let call = if callee.indirect {
                            let target = emit.b.ins().fcvt_to_uint_sat(types::I64, arguments[0]);
                            let present = emit.b.ins().icmp_imm_s(IntCC::NotEqual, target, 0);
                            let zero = emit.b.ins().f64const(0.0);
                            emit.guard(present, FAULT_ACCESS, 0, zero, zero);
                            let expected = emit.b.import_signature(c_signature(module, &callee));
                            emit.b.ins().call_indirect(expected, target, &converted)
                        } else {
                            emit.b.ins().call(callee_refs[name], &converted)
                        };
                        let result = match emit.b.inst_results(call).first().copied() {
                            Some(value) => from_c(&mut emit.b, value, callee.c_return()),
                            None => emit.b.ins().iconst(types::I8, 0),
                        };
                        stack.push(result);
                        continue;
                    }
                    let mut call_args = vec![emit.ctx_ptr];
                    for (index, value) in arguments.iter().enumerate() {
                        let given = state.stack[state.stack.len() - count + index];
                        let text = state.texts[state.texts.len() - count + index].clone();
                        let expected = callee.params[index];
                        let argument = if given == expected {
                            *value
                        } else if expected == T::Val {
                            emit.boxed(*value, given, text.as_ref())
                        } else {
                            let ty = callee.declared[index].unwrap_or(if expected == T::Bool { Ty::Bool } else { Ty::Num });
                            let site = emit.tables.borrow_mut().site(Site::Argument { index, function: name.clone(), ty });
                            let site = emit.word(site);
                            if expected == T::Bool {
                                let flag = emit.rt("h_unbox_bool", &[*value, site]);
                                emit.check_fault(false);
                                emit.b.ins().ireduce(types::I8, flag)
                            } else {
                                let number = emit.rt("h_unbox_num", &[*value, site]);
                                emit.check_fault(false);
                                number
                            }
                        };
                        if expected == T::Val {
                            if let Some(ty) = callee.declared[index] {
                                if ty != Ty::Any {
                                    let site = emit.tables.borrow_mut().site(Site::Argument { index, function: name.clone(), ty });
                                    let site = emit.word(site);
                                    emit.rt("h_check", &[argument, site]);
                                    emit.check_fault(false);
                                }
                            }
                        }
                        call_args.push(argument);
                    }
                    if callee.ret == T::F32x8 {
                        let destination = emit.slot8();
                        call_args.push(destination);
                    }
                    let call = emit.b.ins().call(callee_refs[name], &call_args);
                    let result = emit.b.inst_results(call)[0];
                    emit.check_fault(true);
                    stack.push(result);
                }
                Op::Return => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let given = top_ty(0);
                    let literal = top_text(0);
                    let result = match sig.ret {
                        T::Val => {
                            let handle = emit.boxed(value, given, literal.as_ref());
                            if let Some(ty) = sig.ret_declared {
                                if ty != Ty::Any {
                                    let site = emit.tables.borrow_mut().site(Site::Return { function: function.name.clone(), ty });
                                    let site = emit.word(site);
                                    emit.rt("h_check", &[handle, site]);
                                    emit.check_fault(false);
                                }
                            }
                            handle
                        }
                        T::Num | T::Bool if given == T::Val => {
                            let ty = sig.ret_declared.unwrap_or(Ty::Num);
                            let site = emit.tables.borrow_mut().site(Site::Return { function: function.name.clone(), ty });
                            let site = emit.word(site);
                            if sig.ret == T::Bool {
                                let flag = emit.rt("h_unbox_bool", &[value, site]);
                                emit.check_fault(false);
                                emit.b.ins().ireduce(types::I8, flag)
                            } else {
                                let number = emit.rt("h_unbox_num", &[value, site]);
                                emit.check_fault(false);
                                number
                            }
                        }
                        _ => match emit.dest {
                            Some(dest) => {
                                emit.copy8(dest, value);
                                dest
                            }
                            None => value,
                        },
                    };
                    emit.epilogue();
                    emit.b.ins().return_(&[result]);
                    terminated = true;
                }
                Op::Pop => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    if top_ty(0) == T::Val {
                        emit.rt("h_drop", &[value]);
                    }
                }
                Op::CallNative(native, count) => {
                    let split = stack.len() - count;
                    let arguments: Vec<ir::Value> = stack.split_off(split);
                    let tys: Vec<T> = state.stack[state.stack.len() - count..].to_vec();
                    let consts: Vec<Option<f64>> = state.consts[state.consts.len() - count..].to_vec();
                    let texts: Vec<Option<Rc<str>>> = state.texts[state.texts.len() - count..].to_vec();
                    if typed_native(native.name(), &tys, &consts, &texts).is_err() {
                        let (pointer, number) = emit.arguments(&arguments, &tys, &texts);
                        let index = emit.tables.borrow_mut().native(*native);
                        let index = emit.word(index);
                        let handle = emit.rt("h_native", &[index, pointer, number]);
                        emit.check_fault(false);
                        stack.push(handle);
                        continue;
                    }
                    if native.name() == "asm::inline" {
                        let name = inline_symbol(texts[0].as_deref().unwrap_or(""));
                        let signature = module.make_signature();
                        let id = module.declare_function(&name, Linkage::Import, &signature).map_err(|error| error.to_string())?;
                        let reference = module.declare_func_in_func(id, emit.b.func);
                        emit.b.ins().call(reference, &[]);
                        stack.push(emit.b.ins().iconst(types::I8, 0));
                        continue;
                    }
                    if let Some(item) = native.name().strip_prefix("asm::") {
                        let reference = emit.asm[item];
                        let call = emit.b.ins().call(reference, &arguments);
                        let result = match emit.b.inst_results(call).first() {
                            Some(value) => *value,
                            None => emit.b.ins().iconst(types::I8, 0),
                        };
                        stack.push(result);
                        continue;
                    }
                    if let Some(math) = native.name().strip_prefix("calc::") {
                        let result = emit.calc(math, &arguments);
                        stack.push(result);
                        continue;
                    }
                    if native.name() == "raw::static" {
                        let bytes = texts[0].as_deref().unwrap_or("").as_bytes().to_vec();
                        let length = bytes.len() as i64;
                        let data = module.declare_anonymous_data(false, false).map_err(|error| error.to_string())?;
                        let mut description = cranelift_module::DataDescription::new();
                        description.define(bytes.into_boxed_slice());
                        module.define_data(data, &description).map_err(|error| error.to_string())?;
                        let global = module.declare_data_in_func(data, emit.b.func);
                        let base = emit.b.ins().symbol_value(types::I64, global);
                        let slot = emit.b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 16, 3));
                        let address = emit.b.ins().stack_addr(types::I64, slot, 0);
                        let size = emit.b.ins().iconst(types::I64, length);
                        emit.b.ins().store(MemFlagsData::trusted(), base, address, 0);
                        emit.b.ins().store(MemFlagsData::trusted(), size, address, 8);
                        stack.push(address);
                        continue;
                    }
                    if let Some(item) = native.name().strip_prefix("raw::") {
                        let result = emit.raw(item, &arguments, &texts);
                        stack.push(result);
                        continue;
                    }
                    let item = native.name().strip_prefix("simd::").ok_or("unsupported native reached code generation")?;
                    let eight = tys.contains(&T::F32x8) || matches!(item, "f32x8" | "splat_f32x8" | "load_f32x8");
                    let result = if eight { emit.simd8(item, &arguments, &tys) } else { emit.simd(item, &arguments, &tys, &consts) };
                    stack.push(result);
                }
                Op::MakeRecord(info) => {
                    let count = info.fields().len();
                    let split = stack.len() - count;
                    let arguments: Vec<ir::Value> = stack.split_off(split);
                    let tys: Vec<T> = state.stack[state.stack.len() - count..].to_vec();
                    let texts: Vec<Option<Rc<str>>> = state.texts[state.texts.len() - count..].to_vec();
                    let (pointer, number) = emit.arguments(&arguments, &tys, &texts);
                    let index = emit.tables.borrow_mut().info(info);
                    let index = emit.word(index);
                    let handle = emit.rt("h_make_record", &[index, pointer, number]);
                    emit.check_fault(false);
                    stack.push(handle);
                }
                Op::MakeVariant(info, tag) => {
                    let count = info.variants()[*tag].fields.len();
                    let split = stack.len() - count;
                    let arguments: Vec<ir::Value> = stack.split_off(split);
                    let tys: Vec<T> = state.stack[state.stack.len() - count..].to_vec();
                    let texts: Vec<Option<Rc<str>>> = state.texts[state.texts.len() - count..].to_vec();
                    let (pointer, number) = emit.arguments(&arguments, &tys, &texts);
                    let index = emit.tables.borrow_mut().info(info);
                    let index = emit.word(index);
                    let tag = emit.word(*tag as u32);
                    let handle = emit.rt("h_make_variant", &[index, tag, pointer, number]);
                    emit.check_fault(false);
                    stack.push(handle);
                }
                Op::GetField(name) => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let handle = emit.boxed(value, top_ty(0), top_text(0).as_ref());
                    let index = emit.tables.borrow_mut().name(name);
                    let index = emit.word(index);
                    let result = emit.rt("h_get_field", &[handle, index]);
                    emit.check_fault(false);
                    stack.push(result);
                }
                Op::Payload(position) => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let handle = emit.boxed(value, top_ty(0), top_text(0).as_ref());
                    let position = emit.word(*position as u32);
                    let result = emit.rt("h_payload", &[handle, position]);
                    emit.check_fault(false);
                    stack.push(result);
                }
                Op::SetPath(path) => {
                    let root = stack.pop().ok_or("stack underflow")?;
                    let value = stack.pop().ok_or("stack underflow")?;
                    let root = emit.boxed(root, top_ty(0), top_text(0).as_ref());
                    let value = emit.boxed(value, top_ty(1), top_text(1).as_ref());
                    let index = emit.tables.borrow_mut().path(path);
                    let index = emit.word(index);
                    let result = emit.rt("h_set_path", &[root, value, index]);
                    emit.check_fault(false);
                    stack.push(result);
                }
                Op::IsVariant(info, tag) => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let handle = emit.boxed(value, top_ty(0), top_text(0).as_ref());
                    let index = emit.tables.borrow_mut().info(info);
                    let index = emit.word(index);
                    let tag = emit.word(*tag as u32);
                    let flag = emit.rt("h_is_variant", &[handle, index, tag]);
                    let flag = emit.b.ins().ireduce(types::I8, flag);
                    stack.push(flag);
                }
                Op::TryBegin(target) => {
                    try_stacks.insert(*target, stack.clone());
                }
                Op::TryEnd => {}
                Op::Unwrap => {
                    let value = stack.pop().ok_or("stack underflow")?;
                    let handle = emit.boxed(value, top_ty(0), top_text(0).as_ref());
                    let result = emit.rt("h_unwrap", &[handle]);
                    emit.check_fault(false);
                    let early = emit.b.create_block();
                    let proceed = emit.b.create_block();
                    emit.b.set_cold_block(early);
                    let failed = emit.b.ins().icmp_imm_s(IntCC::SignedLessThan, result, 0);
                    emit.b.ins().brif(failed, early, &[], proceed, &[]);
                    emit.b.switch_to_block(early);
                    let positive = emit.b.ins().ineg(result);
                    emit.epilogue();
                    emit.b.ins().return_(&[positive]);
                    emit.b.switch_to_block(proceed);
                    stack.push(result);
                }
                Op::MakeClosure(name, count) => {
                    let split = stack.len() - count;
                    let arguments: Vec<ir::Value> = stack.split_off(split);
                    let tys: Vec<T> = state.stack[state.stack.len() - count..].to_vec();
                    let texts: Vec<Option<Rc<str>>> = state.texts[state.texts.len() - count..].to_vec();
                    let (pointer, number) = emit.arguments(&arguments, &tys, &texts);
                    let index = emit.tables.borrow_mut().name(name);
                    let index = emit.word(index);
                    let handle = emit.rt("h_closure", &[index, pointer, number]);
                    stack.push(handle);
                }
                Op::CallValue(count, labels) => {
                    let split = stack.len() - count;
                    let arguments: Vec<ir::Value> = stack.split_off(split);
                    let tys: Vec<T> = state.stack[state.stack.len() - count..].to_vec();
                    let texts: Vec<Option<Rc<str>>> = state.texts[state.texts.len() - count..].to_vec();
                    let callee = stack.pop().ok_or("stack underflow")?;
                    let callee_ty = state.stack[state.stack.len() - count - 1];
                    let callee_text = state.texts[state.texts.len() - count - 1].clone();
                    let callee = emit.boxed(callee, callee_ty, callee_text.as_ref());
                    let (pointer, number) = emit.arguments(&arguments, &tys, &texts);
                    let set = emit.tables.borrow_mut().label_set(labels);
                    let set = emit.word(set);
                    let handle = emit.rt("h_call_value", &[callee, pointer, number, set]);
                    emit.check_fault(true);
                    stack.push(handle);
                }
                _ => return Err("unsupported operation reached code generation".into()),
            }
        }
        if !terminated {
            return Err("control falls off the end of the function".into());
        }

        for (target, stub) in &stubs {
            emit.b.switch_to_block(*stub);
            let recovered = emit.rt("h_catch", &[]);
            let lost = emit.b.ins().icmp_imm_s(IntCC::Equal, recovered, 0);
            let resume = emit.b.create_block();
            emit.b.ins().brif(lost, exit, &[], resume, &[]);
            emit.b.switch_to_block(resume);
            let restored = emit.body_depth;
            emit.b.ins().store(MemFlagsData::trusted(), restored, ctx_for_faults, DEPTH_OFFSET);
            let mut values = try_stacks.get(target).cloned().unwrap_or_default();
            values.push(recovered);
            emit.b.ins().jump(blocks[target], &block_args(&values));
        }

        let Faults { recursion, exit } = emit.faults;
        let mut b = emit.b;
        if let Some(block) = recursion {
            b.switch_to_block(block);
            let value = b.ins().iconst(types::I32, i64::from(FAULT_RECURSION));
            b.ins().store(MemFlagsData::trusted(), value, ctx_for_faults, FAULT_OFFSET);
            let function = b.ins().iconst(types::I32, i64::from(findex));
            let zero = b.ins().iconst(types::I32, 0);
            let one = b.ins().iconst(types::I32, 1);
            b.ins().store(MemFlagsData::trusted(), one, ctx_for_faults, TRACE_LEN_OFFSET);
            b.ins().store(MemFlagsData::trusted(), function, ctx_for_faults, TRACE_OFFSET);
            b.ins().store(MemFlagsData::trusted(), zero, ctx_for_faults, TRACE_OFFSET + 4);
            b.ins().jump(exit, &[]);
        }
        b.switch_to_block(exit);
        let zero = zero_of(&mut b, sig.ret);
        b.ins().return_(&[zero]);
        b.seal_all_blocks();
        b.finalize(config);
    }

    let text = if std::env::var_os("FABRIC_JIT_DEBUG").is_some() { context.func.display().to_string() } else { String::new() };
    let clif = if CAPTURE_IR.with(|flag| flag.get()) { context.func.display().to_string() } else { String::new() };
    module.define_function(id, &mut context).map_err(|error| format!("code generation failed: {error:?}\n{text}"))?;
    if FREESTANDING.with(|flag| flag.get()) {
        let frame = context.compiled_code().map(|code| frame_size(code.code_buffer())).unwrap_or(0);
        REPORTS.with(|reports| reports.borrow_mut().push(Report { function: function.name.to_string(), frame, clif }));
    }
    module.clear_context(&mut context);
    Ok(())
}

fn frame_size(code: &[u8]) -> u32 {
    let Some(start) = code.windows(4).position(|window| window == [0x55, 0x48, 0x89, 0xE5]) else { return 16 };
    let after = &code[start + 4..];
    let reserved = match after {
        [0x48, 0x83, 0xEC, amount, ..] => u32::from(*amount),
        [0x48, 0x81, 0xEC, a, b, c, d, ..] => u32::from_le_bytes([*a, *b, *c, *d]),
        _ => 0,
    };
    reserved + 16
}

fn define_thunk(
    module: &mut JITModule,
    builder_ctx: &mut FunctionBuilderContext,
    sig: &Sig,
    target: FuncId,
    id: FuncId,
) -> Result<(), String> {
    let config = module.target_config();
    let mut context = module.make_context();
    context.func.signature.params.push(AbiParam::new(types::I64));
    context.func.signature.params.push(AbiParam::new(types::I64));
    context.func.signature.params.push(AbiParam::new(types::I64));
    context.func.signature.returns.push(AbiParam::new(types::I64));
    let callee = module.declare_func_in_func(target, &mut context.func);
    {
        let mut b = FunctionBuilder::new(&mut context.func, builder_ctx);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let ctx_ptr = b.block_params(entry)[0];
        let args = b.block_params(entry)[1];
        let out = b.block_params(entry)[2];
        let mut call_args = vec![ctx_ptr];
        let mut offset = 0i32;
        for ty in &sig.params {
            let flags = if ty.is_vector() { vector_flags() } else { MemFlagsData::trusted() };
            if *ty == T::F32x8 {
                call_args.push(b.ins().iadd_imm_s(args, i64::from(offset)));
                offset += 32;
            } else {
                call_args.push(b.ins().load(ty.clif(), flags, args, offset));
                offset += 16;
            }
        }
        if sig.ret == T::F32x8 {
            call_args.push(out);
        }
        let call = b.ins().call(callee, &call_args);
        let result = b.inst_results(call)[0];
        let bits = match sig.ret {
            T::Num => b.ins().bitcast(types::I64, MemFlagsData::new(), result),
            T::Bool | T::Unit | T::Text => b.ins().uextend(types::I64, result),
            T::Val => result,
            T::Block | T::F32x8 => b.ins().iconst(types::I64, 0),
            T::F32x4 | T::I32x4 => {
                b.ins().store(vector_flags(), result, out, 0);
                b.ins().iconst(types::I64, 0)
            }
        };
        b.ins().return_(&[bits]);
        b.seal_all_blocks();
        b.finalize(config);
    }
    module.define_function(id, &mut context).map_err(|error| format!("code generation failed: {error:?}"))?;
    module.clear_context(&mut context);
    Ok(())
}

fn fault_message(fault: u32, site: u32, a: f64, b: f64) -> String {
    let vector = |item: &str| item.to_string();
    let item = match site {
        SITE_LOAD_F32X4 => Some(vector("load_f32x4")),
        SITE_LOAD_I32X4 => Some(vector("load_i32x4")),
        SITE_STORE_VECTOR => Some(vector("store")),
        SITE_LOAD_F32X8 => Some(vector("load_f32x8")),
        SITE_STORE_VECTOR8 => Some(vector("store")),
        _ => None,
    };
    match (fault, site) {
        (FAULT_PLAIN, SITE_CLAMP) => format!("calc::clamp: low ({a}) is greater than high ({b})"),
        (FAULT_PLAIN, SITE_MISALIGNED) => format!("raw: an atomic access must be aligned to {a} bytes; align the block and the offset"),
        (FAULT_PLAIN, _) => "calc::smoothstep: the edges must differ".into(),
        (FAULT_EXACT, 7) => "raw::load: the value does not fit a Fabric number exactly (limit ±2^53)".into(),
        (FAULT_EXACT, _) => "raw::load: the value does not fit a Fabric number exactly (limit 2^53)".into(),
        (FAULT_RANGE, _) => {
            if !a.is_finite() || a.fract() != 0.0 {
                format!("raw::store: {a} is not a whole number")
            } else {
                format!("raw::store: {a} does not fit {}; use raw::wrap to truncate it first", TYPE_NAMES[site as usize])
            }
        }
        _ => {
            let width = if matches!(site, SITE_LOAD_F32X8 | SITE_STORE_VECTOR8) { 32 } else if item.is_some() { 16 } else { type_width(site) };
            let valid = a.is_finite() && a.fract() == 0.0 && a >= 0.0;
            match item {
                Some(item) if !valid => format!("simd::{item} needs a whole, non-negative byte offset"),
                Some(item) => format!("simd::{item} touches bytes {a}..{} of a block that is {b} bytes", a + width as f64),
                None if !a.is_finite() || a.fract() != 0.0 => format!("argument 2 must be a whole number within ±2^53, got {a}"),
                None if a < 0.0 => format!("argument 2 must not be negative, got {a}"),
                None => format!("raw: bytes {a}..{} are outside the block (size {b})", a + width as f64),
            }
        }
    }
}

pub(crate) struct Planned {
    pub sigs: HashMap<Name, Sig>,
    pub plans: HashMap<Name, Plan>,
    pub rejected: HashMap<Name, String>,
    pub targets: HashSet<Name>,
    pub gtypes: HashMap<Name, T>,
}

fn needs_runtime(plan: &Plan, sig: &Sig) -> Option<&'static str> {
    let heap = |ty: &T| *ty == T::Val;
    if sig.params.iter().any(heap) || heap(&sig.ret) || plan.vars.iter().any(|(_, ty)| heap(ty)) || plan.states.iter().flatten().any(|state| state.stack.iter().any(heap)) {
        Some("it needs the host runtime (strings, records, containers or values without a declared type)")
    } else {
        None
    }
}

fn extern_symbol(function: &Function) -> Option<Name> {
    function.attrs.iter().find(|attr| &*attr.name == "extern").map(|attr| attr.arg.clone().unwrap_or_else(|| function.name.clone()))
}

fn foreign(function: &Function, sig: &mut Sig, freestanding: bool) -> Result<(), String> {
    let find = |name: &str| function.attrs.iter().find(|attr| &*attr.name == name);
    let symbol = extern_symbol(function);
    let indirect = find("indirect").is_some();
    if !freestanding {
        return match (symbol, indirect) {
            (None, false) => Ok(()),
            (Some(_), _) => Err("`@extern` functions exist only in freestanding builds".into()),
            _ => Err("`@indirect` functions exist only in freestanding builds".into()),
        };
    }
    if indirect {
        if symbol.is_some() || find("export").is_some() {
            return Err("`@indirect` cannot be combined with `@extern` or `@export`".into());
        }
        if sig.params.first() != Some(&T::Num) {
            return Err("the first parameter of an `@indirect` function is the address to call and must be a number".into());
        }
        sig.indirect = true;
        sig.external = Some(function.name.clone());
    } else {
        sig.external = symbol;
    }
    if let Some(attr) = find("abi") {
        if sig.external.is_none() && find("export").is_none() {
            return Err("`@abi` applies to `@extern`, `@export` and `@indirect` functions".into());
        }
        let text = attr.arg.clone().ok_or("`@abi` needs a signature such as `@abi(\"ptr,i32->i32\")`")?;
        sig.abi = Some(Rc::new(abi_of(&text, &sig.params[usize::from(indirect)..], sig.ret)?));
    }
    Ok(())
}

pub(crate) fn plan(functions: &[&Rc<Function>], hints: &HashMap<Name, Ty>, closure_targets: &HashSet<Name>, freestanding: bool) -> Planned {
    let _mode = ModeGuard::set(freestanding);
    let mut sigs: HashMap<Name, Sig> = HashMap::new();
    let mut rejected: HashMap<Name, String> = HashMap::new();
    for function in functions {
        match signature_of(function) {
            Some(mut sig) => {
                match foreign(function, &mut sig, freestanding) {
                    Ok(()) => {
                        sigs.insert(function.name.clone(), sig);
                    }
                    Err(reason) => {
                        rejected.insert(function.name.clone(), reason);
                    }
                }
            }
            None => {
                rejected.insert(function.name.clone(), "it yields, so it runs as a task on the VM".into());
            }
        }
    }
    let gtypes: HashMap<Name, T> = hints.iter().filter_map(|(name, ty)| T::from_ty(Some(*ty)).map(|ty| (name.clone(), ty))).collect();
    let mut targets: HashSet<Name> = if freestanding { HashSet::new() } else { closure_targets.clone() };
    if !freestanding {
        for function in functions {
            for op in &function.code {
                if let Op::MakeClosure(name, _) = op {
                    targets.insert(name.clone());
                }
            }
        }
    }
    let mut plans: HashMap<Name, Plan> = HashMap::new();
    loop {
        let mut changed = false;
        plans.clear();
        let snapshot = sigs.clone();
        let closures_ok = !freestanding && targets.iter().all(|target| snapshot.contains_key(target));
        let facts = Facts { sigs: &snapshot, gtypes: &gtypes, closures_ok };
        for function in functions {
            let Some(own) = snapshot.get(&function.name) else {
                continue;
            };
            if own.external.is_some() {
                continue;
            }
            let outcome = analyze(function, &facts).and_then(|plan| match own_runtime_check(freestanding, &plan, own) {
                Some(reason) => Err(reason.to_string()),
                None => Ok(plan),
            });
            match outcome {
                Ok(plan) => {
                    plans.insert(function.name.clone(), plan);
                }
                Err(reason) if reason == WIDEN_RETURN => {
                    if freestanding {
                        rejected.insert(function.name.clone(), "a function that returns a value must declare its result type (`-> $[number]`) in a freestanding build".into());
                        sigs.remove(&function.name);
                    } else if let Some(sig) = sigs.get_mut(&function.name) {
                        sig.ret = T::Val;
                    }
                    changed = true;
                }
                Err(reason) => {
                    rejected.insert(function.name.clone(), reason);
                    sigs.remove(&function.name);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Planned { sigs, plans, rejected, targets, gtypes }
}

fn own_runtime_check(freestanding: bool, plan: &Plan, sig: &Sig) -> Option<&'static str> {
    if freestanding { needs_runtime(plan, sig) } else { None }
}

pub(crate) struct ModeGuard(bool);

impl ModeGuard {
    pub fn set(on: bool) -> Self {
        let previous = FREESTANDING.with(|flag| flag.replace(on));
        ModeGuard(previous)
    }
}

impl Drop for ModeGuard {
    fn drop(&mut self) {
        FREESTANDING.with(|flag| flag.set(self.0));
    }
}

impl Jit {
    pub fn compile<'a>(
        functions: impl Iterator<Item = &'a Rc<Function>>,
        hints: &HashMap<Name, Ty>,
        closure_targets: &HashSet<Name>,
    ) -> Result<Jit, String> {
        let functions: Vec<&Rc<Function>> = functions.collect();
        let mut report: Vec<(Name, Result<(), String>)> = Vec::new();
        let Planned { sigs, plans, rejected, targets, gtypes } = plan(&functions, hints, closure_targets, false);
        let sigs = Rc::new(sigs);

        let mut flags = settings::builder();
        flags.set("opt_level", "speed").map_err(|error| error.to_string())?;
        flags.set("is_pic", "false").map_err(|error| error.to_string())?;
        let isa = cranelift_native::builder()
            .map_err(|error| error.to_string())?
            .finish(settings::Flags::new(flags))
            .map_err(|error| error.to_string())?;
        let mut builder = JITBuilder::with_isa(isa, default_libcall_names());
        for (name, _, address) in MATH_HELPERS {
            builder.symbol(format!("fabric_{name}"), address);
        }
        let runtime = jitrt::table();
        for (name, address, _, _) in &runtime {
            builder.symbol(format!("fabric_rt_{name}"), *address);
        }
        let mut module = JITModule::new(builder);

        let mut helper_ids: Vec<(&'static str, FuncId)> = Vec::new();
        for (name, arity, _) in MATH_HELPERS {
            let mut helper_sig = module.make_signature();
            for _ in 0..arity {
                helper_sig.params.push(AbiParam::new(types::F64));
            }
            helper_sig.returns.push(AbiParam::new(types::F64));
            let id = module.declare_function(&format!("fabric_{name}"), Linkage::Import, &helper_sig).map_err(|e| e.to_string())?;
            helper_ids.push((name, id));
        }
        let mut runtime_ids: Vec<(&'static str, FuncId)> = Vec::new();
        for (name, _, params, ret) in &runtime {
            let mut helper_sig = module.make_signature();
            helper_sig.params.push(AbiParam::new(types::I64));
            for param in params {
                helper_sig.params.push(AbiParam::new(*param));
            }
            if let Some(ret) = ret {
                helper_sig.returns.push(AbiParam::new(*ret));
            }
            let id = module.declare_function(&format!("fabric_rt_{name}"), Linkage::Import, &helper_sig).map_err(|e| e.to_string())?;
            runtime_ids.push((name, id));
        }

        let mut ids: HashMap<Name, FuncId> = HashMap::new();
        let mut thunk_ids: HashMap<Name, FuncId> = HashMap::new();
        let mut thunk_sig = module.make_signature();
        thunk_sig.params.push(AbiParam::new(types::I64));
        thunk_sig.params.push(AbiParam::new(types::I64));
        thunk_sig.params.push(AbiParam::new(types::I64));
        thunk_sig.returns.push(AbiParam::new(types::I64));
        for function in &functions {
            if let Some(sig) = sigs.get(&function.name) {
                if !plans.contains_key(&function.name) {
                    continue;
                }
                let id = module
                    .declare_function(&format!("fabric:{}", function.name), Linkage::Local, &signature(&module, sig))
                    .map_err(|e| e.to_string())?;
                ids.insert(function.name.clone(), id);
                let thunk = module
                    .declare_function(&format!("fabric:{}:entry", function.name), Linkage::Export, &thunk_sig)
                    .map_err(|e| e.to_string())?;
                thunk_ids.insert(function.name.clone(), thunk);
            }
        }

        let mut cell_names: Vec<Name> = Vec::new();
        for function in &functions {
            if plans.contains_key(&function.name) {
                for (name, _) in global_uses(function) {
                    if !cell_names.contains(&name) {
                        cell_names.push(name);
                    }
                }
            }
        }
        let cell_types: Vec<T> = cell_names.iter().map(|name| gtypes.get(name).copied().unwrap_or(T::Val)).collect();
        let cells: Rc<HashMap<Name, (usize, T)>> =
            Rc::new(cell_names.iter().enumerate().map(|(index, name)| (name.clone(), (index, cell_types[index]))).collect());
        let tables: Rc<RefCell<Tables>> = Rc::new(RefCell::new(Tables::default()));
        tables.borrow_mut().cell_names = cell_names.clone();
        let mut builder_ctx = FunctionBuilderContext::new();
        let mut compiled: Vec<Name> = Vec::new();
        for (findex, function) in functions.iter().enumerate() {
            let Some(plan) = plans.get(&function.name) else {
                continue;
            };
            let sig = &sigs[&function.name];
            let outcome = define(
                &mut module,
                &mut builder_ctx,
                function,
                plan,
                sig,
                &ids,
                &sigs,
                &helper_ids,
                &runtime_ids,
                &[],
                &cells,
                &tables,
                findex as u32,
                ids[&function.name],
            )
            .and_then(|()| define_thunk(&mut module, &mut builder_ctx, sig, ids[&function.name], thunk_ids[&function.name]));
            match outcome {
                Ok(()) => compiled.push(function.name.clone()),
                Err(reason) => return Err(format!("`{}`: {reason}", function.name)),
            }
        }
        module.finalize_definitions().map_err(|error| error.to_string())?;

        let mut entries = HashMap::new();
        for name in &compiled {
            let address = module.get_finalized_function(thunk_ids[name]);
            let thunk: Thunk = unsafe { std::mem::transmute::<*const u8, Thunk>(address) };
            let sig = &sigs[name];
            let mut reach: Vec<Name> = vec![name.clone()];
            let mut uses: Vec<(usize, bool)> = Vec::new();
            let mut expanded = false;
            let mut at = 0;
            while at < reach.len() {
                let function = functions.iter().find(|function| function.name == reach[at]).expect("compiled function");
                for op in &function.code {
                    match op {
                        Op::Call(callee, _) => {
                            if !reach.contains(callee) {
                                reach.push(callee.clone());
                            }
                        }
                        Op::CallValue(..) if !expanded => {
                            expanded = true;
                            let mut all: Vec<&Name> = targets.iter().collect();
                            all.sort();
                            for target in all {
                                if !reach.contains(target) {
                                    reach.push(target.clone());
                                }
                            }
                        }
                        _ => {}
                    }
                }
                for (global, writes) in global_uses(function) {
                    let index = cells[&global].0;
                    match uses.iter_mut().find(|(known, _)| *known == index) {
                        Some(entry) => entry.1 |= writes,
                        None => uses.push((index, writes)),
                    }
                }
                at += 1;
            }
            entries.insert(
                name.clone(),
                Rc::new(Entry { name: name.clone(), thunk, params: sig.params.clone(), declared: sig.declared.clone(), ret: sig.ret, uses }),
            );
        }
        for function in &functions {
            let status = match rejected.get(&function.name) {
                Some(reason) => Err(reason.clone()),
                None => Ok(()),
            };
            report.push((function.name.clone(), status));
        }
        report.sort_by(|a, b| a.0.cmp(&b.0));
        let mut heap = Box::new(Heap::default());
        let table_pointer = tables.as_ptr() as *const Tables;
        let ctx = Box::new(Ctx {
            fault: 0,
            depth: 0,
            limit: 0,
            site: 0,
            a: 0.0,
            b: 0.0,
            trace_len: 0,
            padding: 0,
            trace: [0; 64],
            cells: std::ptr::null_mut(),
            heap: &mut *heap,
            tables: table_pointer,
            host: std::ptr::null_mut(),
            jit: std::ptr::null_mut(),
        });
        Ok(Jit {
            entries,
            report,
            ctx,
            names: functions.iter().map(|function| function.name.clone()).collect(),
            cells: cell_names.iter().cloned().zip(cell_types).collect(),
            heap,
            _tables: tables,
            busy: false,
            _module: module,
        })
    }

    pub fn trace(&self) -> Vec<(Name, usize)> {
        let count = (self.ctx.trace_len as usize).min(32);
        (0..count)
            .filter_map(|index| {
                let name = self.names.get(self.ctx.trace[index * 2] as usize)?;
                Some((name.clone(), self.ctx.trace[index * 2 + 1] as usize))
            })
            .collect()
    }

    pub fn report(&self) -> &[(Name, Result<(), String>)] {
        &self.report
    }

    fn pack(&mut self, entry: &Entry, args: &[Value], raw: &mut Raw) -> Result<Packed, String> {
        let mut slots: Vec<[u64; 2]> = Vec::with_capacity(args.len() + 1);
        let mut regions: Vec<[u64; 2]> = Vec::with_capacity(args.len());
        let mut blocks: Vec<usize> = Vec::new();
        for (index, (ty, value)) in entry.params.iter().zip(args).enumerate() {
            let declared = entry.declared[index];
            let complaint = |ty: Option<Ty>| {
                Site::Argument { index, function: entry.name.clone(), ty: ty.unwrap_or(Ty::Any) }.message(value)
            };
            match (ty, value) {
                (T::Block, Value::Handle(HKind::Block, id)) => {
                    let (base, len) = raw.locate(*id).map_err(|_| complaint(declared))?;
                    regions.push([base as usize as u64, len as u64]);
                    blocks.push(slots.len());
                    slots.push([0, 0]);
                }
                (T::Num, Value::Num(n)) => slots.push([n.to_bits(), 0]),
                (T::Bool, Value::Bool(flag)) => slots.push([u64::from(*flag), 0]),
                (T::F32x4, Value::Vec(lanes)) if matches!(**lanes, Lanes::F32x4(_)) => slots.push(pack(&lanes.bytes())),
                (T::I32x4, Value::Vec(lanes)) if matches!(**lanes, Lanes::I32x4(_)) => slots.push(pack(&lanes.bytes())),
                (T::F32x8, Value::Vec(lanes)) if matches!(**lanes, Lanes::F32x8(_)) => {
                    let bytes = lanes.bytes();
                    slots.push(pack(&bytes[..16]));
                    slots.push(pack(&bytes[16..]));
                }
                (T::Val, value) => {
                    if let Some(ty) = declared {
                        if ty != Ty::Any && !value.fits(ty) {
                            return Err(complaint(declared));
                        }
                    }
                    let handle = self.heap.alloc(value.clone());
                    slots.push([handle as u64, 0]);
                }
                _ => return Err(complaint(declared)),
            }
        }
        for (region, slot) in blocks.iter().enumerate() {
            slots[*slot][0] = &regions[region] as *const [u64; 2] as usize as u64;
        }
        Ok(Packed { slots, regions })
    }

    fn unpack(&mut self, ret: T, bits: u64, out: &[u8; 32]) -> Value {
        match ret {
            T::Num => Value::Num(f64::from_bits(bits)),
            T::Bool => Value::Bool(bits & 0xFF != 0),
            T::Val => self.heap.take(bits as i64).unwrap_or(Value::Nil),
            T::Unit | T::Text | T::Block => Value::Nil,
            T::F32x8 => Value::Vec(Rc::new(Lanes::from_bytes(VKind::F32x8, out))),
            T::F32x4 => Value::Vec(Rc::new(Lanes::from_bytes(VKind::F32x4, &out[..16]))),
            T::I32x4 => Value::Vec(Rc::new(Lanes::from_bytes(VKind::I32x4, &out[..16]))),
        }
    }

    pub fn call(&mut self, name: &str, args: &[Value], depth: usize, limit: usize, globals: &mut Table, host: &mut Host<'_>) -> Option<Result<Value, String>> {
        if self.busy {
            return None;
        }
        let entry = self.entries.get(name)?.clone();
        if entry.params.len() != args.len() {
            return None;
        }
        self.heap.clear();
        let packed = match self.pack(&entry, args, &mut host.state.raw) {
            Ok(packed) => packed,
            Err(_) => {
                self.heap.clear();
                return None;
            }
        };
        let mut cells: Vec<u64> = vec![0; self.cells.len()];
        self.heap.declared = vec![None; self.cells.len()];
        for (index, writes) in &entry.uses {
            let (global, ty) = self.cells[*index].clone();
            let Some(slot) = globals.get::<str>(&global) else {
                self.heap.clear();
                return None;
            };
            let blocked = slot.moved
                || slot.loan.exclusive.is_some()
                || (*writes
                    && (slot.borrowed
                        || slot.loan.shared > 0
                        || (ty != T::Val && !matches!((slot.declared, ty), (None, _) | (Some(Ty::Num), T::Num) | (Some(Ty::Bool), T::Bool)))));
            let cell = match (&slot.value, ty) {
                _ if blocked => None,
                (Value::Num(n), T::Num) => Some(n.to_bits()),
                (Value::Bool(flag), T::Bool) => Some(u64::from(*flag)),
                (value, T::Val) => Some(self.heap.alloc(value.clone()) as u64),
                _ => None,
            };
            match cell {
                Some(bits) => {
                    cells[*index] = bits;
                    self.heap.declared[*index] = slot.declared;
                }
                None => {
                    self.heap.clear();
                    return None;
                }
            }
        }
        let mut out = [0u8; 32];
        self.ctx.cells = cells.as_mut_ptr();
        self.ctx.fault = 0;
        self.ctx.trace_len = 0;
        self.ctx.depth = depth.min(DEPTH_CAP) as u32;
        self.ctx.limit = limit.min(DEPTH_CAP) as u32;
        self.ctx.host = host as *mut Host<'_> as *mut ();
        self.ctx.jit = self as *mut Jit;
        self.busy = true;
        let bits = (entry.thunk)(&mut *self.ctx, packed.slots.as_ptr(), &mut out);
        self.busy = false;
        self.ctx.cells = std::ptr::null_mut();
        self.ctx.host = std::ptr::null_mut();
        for (index, writes) in &entry.uses {
            if *writes {
                let (global, ty) = self.cells[*index].clone();
                let value = match ty {
                    T::Bool => Value::Bool(cells[*index] & 0xFF != 0),
                    T::Val => match self.heap.take(cells[*index] as i64) {
                        Some(value) => value,
                        None => continue,
                    },
                    _ => Value::Num(f64::from_bits(cells[*index])),
                };
                if let Some(slot) = globals.get_mut::<str>(&global) {
                    slot.value = value;
                }
            }
        }
        drop(packed);
        let result = match self.ctx.fault {
            0 => Ok(self.unpack(entry.ret, bits, &out)),
            FAULT_MESSAGE => Err(self.heap.error.take().unwrap_or_default()),
            fault => Err(fault_text_for(fault, &self.ctx)),
        };
        self.heap.clear();
        Some(result)
    }

    pub fn invoke(&mut self, name: &str, args: Vec<Value>, host: &mut Host<'_>) -> Result<Value, String> {
        let entry = self.entries.get(name).cloned().ok_or_else(|| format!("{name} is not defined"))?;
        if entry.params.len() != args.len() {
            return Err(format!("{name} takes {} argument(s)", entry.params.len()));
        }
        let packed = self.pack(&entry, &args, &mut host.state.raw)?;
        let mut out = [0u8; 32];
        let bits = (entry.thunk)(&mut *self.ctx, packed.slots.as_ptr(), &mut out);
        drop(packed);
        if self.ctx.fault != 0 {
            return Err(String::new());
        }
        Ok(self.unpack(entry.ret, bits, &out))
    }
}

struct Packed {
    slots: Vec<[u64; 2]>,
    #[allow(dead_code)]
    regions: Vec<[u64; 2]>,
}

fn fault_text_for(fault: u32, ctx: &Ctx) -> String {
    match fault {
        FAULT_DIVISION => "division by zero".into(),
        FAULT_ACCESS | FAULT_RANGE | FAULT_PLAIN | FAULT_EXACT => fault_message(fault, ctx.site, ctx.a, ctx.b),
        _ => "too much recursion".into(),
    }
}
