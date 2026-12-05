// custom compiler - trademarked by wudk

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::bytecode::{Function, Keep, Name, Op, Param, Program};
use crate::natives::Native;
use crate::span::{SourceMap, Span};
use crate::types::{BinOp, Scope, Ty};
use crate::value::Value;

pub const MAGIC: &[u8; 4] = b"FBC\x02";

#[derive(Debug)]
pub struct Image {
    pub program: Program,
    pub files: Vec<(String, String)>,
}

impl Image {
    pub fn source_map(&self) -> SourceMap {
        let mut map = SourceMap::new();
        for (name, text) in &self.files {
            map.add(name.clone(), text.clone());
        }
        map
    }
}

struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn usize(&mut self, value: usize) {
        self.u32(value as u32);
    }

    fn f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn string(&mut self, value: &str) {
        self.usize(value.len());
        self.bytes.extend_from_slice(value.as_bytes());
    }

    fn opt_ty(&mut self, ty: Option<Ty>) {
        match ty {
            Some(ty) => {
                self.u8(1);
                self.u8(ty.tag());
            }
            None => self.u8(0),
        }
    }

    fn span(&mut self, span: Span) {
        self.u32(span.file);
        self.u32(span.start);
        self.u32(span.end);
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Nil => self.u8(0),
            Value::Num(n) => {
                self.u8(1);
                self.f64(*n);
            }
            Value::Text(text) => {
                self.u8(2);
                self.string(text);
            }
            Value::Bool(b) => {
                self.u8(3);
                self.u8(u8::from(*b));
            }
        }
    }

    fn scoped(&mut self, tag: u8, scope: Scope, name: &str) {
        self.u8(tag);
        self.u8(scope.tag());
        self.string(name);
    }

    fn op(&mut self, op: &Op) {
        match op {
            Op::Const(value) => {
                self.u8(0);
                self.value(value);
            }
            Op::Load(scope, name) => self.scoped(1, *scope, name),
            Op::LoadNow => self.u8(2),
            Op::State(scope, name) => self.scoped(3, *scope, name),
            Op::Store(scope, name, ty) => {
                self.scoped(4, *scope, name);
                self.opt_ty(*ty);
            }
            Op::Borrow(scope, name, flag) => {
                self.scoped(5, *scope, name);
                self.u8(u8::from(*flag));
            }
            Op::Release(scope, name) => self.scoped(6, *scope, name),
            Op::IncDec(scope, name, delta, keep) => {
                self.scoped(7, *scope, name);
                self.u8(*delta as u8);
                self.u8(keep.tag());
            }
            Op::Compound(scope, name, op) => {
                self.scoped(8, *scope, name);
                self.u8(op.tag());
            }
            Op::Binary(op) => {
                self.u8(9);
                self.u8(op.tag());
            }
            Op::Neg => self.u8(10),
            Op::Not => self.u8(11),
            Op::AssertBool => self.u8(12),
            Op::Jump(target) => {
                self.u8(13);
                self.usize(*target);
            }
            Op::JumpFalse(target) => {
                self.u8(14);
                self.usize(*target);
            }
            Op::SkipFalse(target) => {
                self.u8(15);
                self.usize(*target);
            }
            Op::Call(name, count) => {
                self.u8(16);
                self.string(name);
                self.usize(*count);
            }
            Op::CallNative(native, count) => {
                self.u8(17);
                self.u8(native.0);
                self.usize(*count);
            }
            Op::Spawn(name, count) => {
                self.u8(18);
                self.string(name);
                self.usize(*count);
            }
            Op::Yield => self.u8(19),
            Op::Dispatch(limited) => {
                self.u8(20);
                self.u8(u8::from(*limited));
            }
            Op::Out(count) => {
                self.u8(21);
                self.usize(*count);
            }
            Op::Pop => self.u8(22),
            Op::Return => self.u8(23),
        }
    }

    fn function(&mut self, function: &Function) {
        self.string(&function.name);
        self.usize(function.params.len());
        for param in &function.params {
            self.string(&param.name);
            self.opt_ty(param.ty);
        }
        self.opt_ty(function.ret);
        self.u8(u8::from(function.yields));
        self.usize(function.code.len());
        for op in &function.code {
            self.op(op);
        }
        self.usize(function.spans.len());
        for span in &function.spans {
            self.span(*span);
        }
    }
}

pub fn encode(program: &Program, map: Option<&SourceMap>) -> Vec<u8> {
    let mut writer = Writer { bytes: MAGIC.to_vec() };
    match map {
        Some(map) => {
            writer.usize(map.len());
            for file in map.files() {
                writer.string(&file.name);
                writer.string(&file.text);
            }
        }
        None => writer.usize(0),
    }
    writer.function(&program.main);
    writer.usize(program.functions.len());
    for function in program.functions.values() {
        writer.function(function);
    }
    writer.bytes
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

type R<T> = Result<T, String>;

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> R<&'a [u8]> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| format!("unexpected end of bytecode at offset {}", self.at))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> R<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().unwrap();
        Ok(u32::from_le_bytes(bytes))
    }

    fn count(&mut self, min_item_size: usize) -> R<usize> {
        let count = self.u32()? as usize;
        let remaining = self.bytes.len() - self.at;
        if count.saturating_mul(min_item_size) > remaining {
            return Err(format!("implausible element count {count} at offset {}", self.at));
        }
        Ok(count)
    }

    fn index(&mut self) -> R<usize> {
        Ok(self.u32()? as usize)
    }

    fn f64(&mut self) -> R<f64> {
        let bytes: [u8; 8] = self.take(8)?.try_into().unwrap();
        Ok(f64::from_le_bytes(bytes))
    }

    fn string(&mut self) -> R<String> {
        let length = self.count(1)?;
        let bytes = self.take(length)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "invalid UTF-8 in bytecode string".to_string())
    }

    fn opt_ty(&mut self) -> R<Option<Ty>> {
        match self.u8()? {
            0 => Ok(None),
            1 => {
                let tag = self.u8()?;
                Ty::from_tag(tag).map(Some).ok_or_else(|| format!("invalid type tag {tag}"))
            }
            other => Err(format!("invalid optional-type marker {other}")),
        }
    }

    fn flag(&mut self) -> R<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(format!("invalid boolean byte {other}")),
        }
    }

    fn scope(&mut self) -> R<Scope> {
        let tag = self.u8()?;
        Scope::from_tag(tag).ok_or_else(|| format!("invalid scope tag {tag}"))
    }

    fn name(&mut self) -> R<Name> {
        Ok(self.string()?.into())
    }

    fn value(&mut self) -> R<Value> {
        match self.u8()? {
            0 => Ok(Value::Nil),
            1 => Ok(Value::Num(self.f64()?)),
            2 => Ok(Value::Text(self.string()?.into())),
            3 => Ok(Value::Bool(self.flag()?)),
            other => Err(format!("invalid value tag {other}")),
        }
    }

    fn binop(&mut self) -> R<BinOp> {
        let tag = self.u8()?;
        BinOp::from_tag(tag).ok_or_else(|| format!("invalid operator tag {tag}"))
    }

    fn op(&mut self) -> R<Op> {
        Ok(match self.u8()? {
            0 => Op::Const(self.value()?),
            1 => Op::Load(self.scope()?, self.name()?),
            2 => Op::LoadNow,
            3 => Op::State(self.scope()?, self.name()?),
            4 => {
                let (scope, name) = (self.scope()?, self.name()?);
                Op::Store(scope, name, self.opt_ty()?)
            }
            5 => {
                let (scope, name) = (self.scope()?, self.name()?);
                Op::Borrow(scope, name, self.flag()?)
            }
            6 => Op::Release(self.scope()?, self.name()?),
            7 => {
                let (scope, name) = (self.scope()?, self.name()?);
                let delta = self.u8()? as i8;
                let tag = self.u8()?;
                let keep = Keep::from_tag(tag).ok_or_else(|| format!("invalid keep tag {tag}"))?;
                Op::IncDec(scope, name, delta, keep)
            }
            8 => {
                let (scope, name) = (self.scope()?, self.name()?);
                Op::Compound(scope, name, self.binop()?)
            }
            9 => Op::Binary(self.binop()?),
            10 => Op::Neg,
            11 => Op::Not,
            12 => Op::AssertBool,
            13 => Op::Jump(self.index()?),
            14 => Op::JumpFalse(self.index()?),
            15 => Op::SkipFalse(self.index()?),
            16 => Op::Call(self.name()?, self.index()?),
            17 => {
                let tag = self.u8()?;
                let native = Native::from_tag(tag).ok_or_else(|| format!("invalid native tag {tag}"))?;
                Op::CallNative(native, self.index()?)
            }
            18 => Op::Spawn(self.name()?, self.index()?),
            19 => Op::Yield,
            20 => Op::Dispatch(self.flag()?),
            21 => Op::Out(self.index()?),
            22 => Op::Pop,
            23 => Op::Return,
            other => return Err(format!("invalid opcode {other}")),
        })
    }

    fn function(&mut self) -> R<Function> {
        let name = self.name()?;
        let param_count = self.count(2)?;
        let mut params = Vec::with_capacity(param_count);
        for _ in 0..param_count {
            params.push(Param {
                name: self.name()?,
                ty: self.opt_ty()?,
            });
        }
        let ret = self.opt_ty()?;
        let yields = self.flag()?;
        let code_count = self.count(1)?;
        let mut code = Vec::with_capacity(code_count);
        for _ in 0..code_count {
            code.push(self.op()?);
        }
        let span_count = self.count(12)?;
        let mut spans = Vec::with_capacity(span_count);
        for _ in 0..span_count {
            let file = self.u32()?;
            let start = self.u32()?;
            let end = self.u32()?;
            spans.push(Span { file, start, end });
        }
        Ok(Function {
            name,
            params,
            ret,
            yields,
            code,
            spans,
        })
    }
}

pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    if bytes.len() < MAGIC.len() || &bytes[..MAGIC.len()] != MAGIC {
        return Err("not a Fabric bytecode file (bad magic number)".into());
    }
    let mut reader = Reader {
        bytes,
        at: MAGIC.len(),
    };
    let file_count = reader.count(8)?;
    let mut files = Vec::with_capacity(file_count);
    for _ in 0..file_count {
        files.push((reader.string()?, reader.string()?));
    }
    let main = Rc::new(reader.function()?);
    let function_count = reader.count(1)?;
    let mut functions: BTreeMap<Name, Rc<Function>> = BTreeMap::new();
    for _ in 0..function_count {
        let function = reader.function()?;
        functions.insert(function.name.clone(), Rc::new(function));
    }
    if reader.at != bytes.len() {
        return Err(format!("{} trailing byte(s) after bytecode", bytes.len() - reader.at));
    }
    Ok(Image {
        program: Program { main, functions },
        files,
    })
}
