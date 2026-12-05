// custom compiler - trademarked by wudk

use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use crate::natives::Native;
use crate::span::{SourceMap, Span};
use crate::types::{BinOp, Scope, Ty};
use crate::value::{show_literal, Value};

pub type Name = Rc<str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Nothing,
    Old,
    New,
}

impl Keep {
    pub fn tag(self) -> u8 {
        match self {
            Keep::Nothing => 0,
            Keep::Old => 1,
            Keep::New => 2,
        }
    }

    pub fn from_tag(tag: u8) -> Option<Keep> {
        match tag {
            0 => Some(Keep::Nothing),
            1 => Some(Keep::Old),
            2 => Some(Keep::New),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Const(Value),
    Load(Scope, Name),
    LoadNow,
    State(Scope, Name),
    Store(Scope, Name, Option<Ty>),
    Borrow(Scope, Name, bool),
    Release(Scope, Name),
    IncDec(Scope, Name, i8, Keep),
    Compound(Scope, Name, BinOp),
    Binary(BinOp),
    Neg,
    Not,
    AssertBool,
    Jump(usize),
    JumpFalse(usize),
    SkipFalse(usize),
    Call(Name, usize),
    CallNative(Native, usize),
    Spawn(Name, usize),
    Yield,
    Dispatch(bool),
    Out(usize),
    Pop,
    Return,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: Name,
    pub ty: Option<Ty>,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: Name,
    pub params: Vec<Param>,
    pub ret: Option<Ty>,
    pub yields: bool,
    pub code: Vec<Op>,
    pub spans: Vec<Span>,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub main: Rc<Function>,
    pub functions: BTreeMap<Name, Rc<Function>>,
}

impl Program {
    pub fn instruction_count(&self) -> usize {
        self.main.code.len()
            + self
                .functions
                .values()
                .map(|function| function.code.len())
                .sum::<usize>()
    }
}

fn scope_word(scope: Scope) -> &'static str {
    match scope {
        Scope::Local => "local",
        Scope::Global => "global",
    }
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Op::Const(value) => write!(f, "const {}", show_literal(value)),
            Op::Load(scope, name) => write!(f, "load {} ${name}", scope_word(*scope)),
            Op::LoadNow => f.write_str("load now"),
            Op::State(scope, name) => write!(f, "state {} ${name}", scope_word(*scope)),
            Op::Store(scope, name, Some(ty)) => {
                write!(f, "store {} ${name} $[{ty}]", scope_word(*scope))
            }
            Op::Store(scope, name, None) => write!(f, "store {} ${name}", scope_word(*scope)),
            Op::Borrow(scope, name, true) => write!(f, "borrow {} ${name}", scope_word(*scope)),
            Op::Borrow(scope, name, false) => write!(f, "unborrow {} ${name}", scope_word(*scope)),
            Op::Release(scope, name) => write!(f, "release {} ${name}", scope_word(*scope)),
            Op::IncDec(scope, name, delta, keep) => {
                let keep = match keep {
                    Keep::Nothing => "",
                    Keep::Old => " keep-old",
                    Keep::New => " keep-new",
                };
                write!(f, "incdec {} ${name} {delta:+}{keep}", scope_word(*scope))
            }
            Op::Compound(scope, name, op) => {
                write!(f, "compound {} ${name} {op}=", scope_word(*scope))
            }
            Op::Binary(op) => write!(f, "binary {op}"),
            Op::Neg => f.write_str("neg"),
            Op::Not => f.write_str("not"),
            Op::AssertBool => f.write_str("assert-bool"),
            Op::Jump(target) => write!(f, "jump {target}"),
            Op::JumpFalse(target) => write!(f, "jump-false {target}"),
            Op::SkipFalse(target) => write!(f, "skip-false {target}"),
            Op::Call(name, count) => write!(f, "call {name}/{count}"),
            Op::CallNative(native, count) => write!(f, "call-native {}/{count}", native.name()),
            Op::Spawn(name, count) => write!(f, "spawn {name}/{count}"),
            Op::Yield => f.write_str("yield"),
            Op::Dispatch(true) => f.write_str("dispatch limit"),
            Op::Dispatch(false) => f.write_str("dispatch"),
            Op::Out(count) => write!(f, "out {count}"),
            Op::Pop => f.write_str("pop"),
            Op::Return => f.write_str("return"),
        }
    }
}

pub fn signature(function: &Function) -> String {
    let params = function
        .params
        .iter()
        .map(|param| match param.ty {
            Some(ty) => format!("${} $[{ty}]", param.name),
            None => format!("${}", param.name),
        })
        .collect::<Vec<_>>()
        .join(", ");
    let ret = function
        .ret
        .map(|ty| format!(" -> $[{ty}]"))
        .unwrap_or_default();
    let tail = if function.yields { " yields" } else { "" };
    format!("{}({params}){ret}{tail}", function.name)
}

pub fn listing_function(map: Option<&SourceMap>, function: &Function) -> String {
    let mut out = format!("== {}\n", signature(function));
    for (index, op) in function.code.iter().enumerate() {
        let location = match (map, function.spans.get(index)) {
            (Some(map), Some(span)) if map.get(span.file).is_some() => {
                let at = map.locate(*span);
                format!("{}:{}", at.line, at.column)
            }
            _ => String::from("-"),
        };
        out.push_str(&format!("{index:4}  {location:<8} {op}\n"));
    }
    out
}

pub fn listing(map: Option<&SourceMap>, program: &Program) -> String {
    let mut out = String::new();
    for function in program.functions.values() {
        out.push_str(&listing_function(map, function));
        out.push('\n');
    }
    out.push_str(&listing_function(map, &program.main));
    out
}
