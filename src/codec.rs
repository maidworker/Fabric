// custom compiler - trademarked by wudk

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::typedef::{Body, TypeInfo};
use crate::bytecode::{Function, Keep, Name, Op, Param, Program};
use crate::natives::Native;
use crate::span::{SourceMap, Span};
use crate::types::{BinOp, Scope, Ty};
use crate::value::Value;

pub const MAGIC: &[u8; 4] = b"FBC\x07";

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
                if let Ty::User(id) = ty {
                    self.string(&crate::types::user_type_name(id));
                }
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
            Value::Sink => self.u8(4),
            Value::Window(id) => {
                self.u8(5);
                self.bytes.extend_from_slice(&id.index().to_le_bytes());
            }
            Value::Frame { window, serial } => {
                self.u8(6);
                self.bytes.extend_from_slice(&window.index().to_le_bytes());
                self.bytes.extend_from_slice(&serial.to_le_bytes());
            }
            Value::Lib(id) => {
                self.u8(7);
                self.bytes.extend_from_slice(&id.index().to_le_bytes());
            }
            Value::Dir(id) => {
                self.u8(8);
                self.bytes.extend_from_slice(&id.index().to_le_bytes());
            }
            Value::Handle(kind, id) => {
                self.u8(9);
                self.u8(kind.index());
                self.bytes.extend_from_slice(&id.to_le_bytes());
            }
            Value::Vec(_) => self.u8(10),
            Value::Record(_) | Value::Variant(_) | Value::Func(_) => self.u8(11),
        }
    }

    fn type_info(&mut self, info: &TypeInfo) {
        self.string(&info.name);
        let fields = |writer: &mut Writer, fields: &[crate::typedef::Field]| {
            writer.usize(fields.len());
            for field in fields {
                writer.string(&field.name);
                writer.opt_ty(field.ty);
                match &field.default {
                    Some(value) => {
                        writer.u8(1);
                        writer.value(value);
                    }
                    None => writer.u8(0),
                }
                writer.u8(field.storage.map_or(255, |scalar| scalar.tag()));
            }
        };
        match &info.body {
            Body::Struct(list) => {
                self.u8(0);
                fields(self, list);
            }
            Body::Enum(variants) => {
                self.u8(1);
                self.usize(variants.len());
                for variant in variants {
                    self.string(&variant.name);
                    fields(self, &variant.fields);
                }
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
                self.string(native.name());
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
            Op::Permute(order) => {
                self.u8(26);
                self.usize(order.len());
                for slot in order {
                    self.usize(*slot);
                }
            }
            Op::Return => self.u8(23),
            Op::Move(scope, name) => {
                self.u8(27);
                self.u8(scope.tag());
                self.string(name);
            }
            Op::BorrowEnter(scope, name, exclusive) => {
                self.u8(28);
                self.u8(scope.tag());
                self.string(name);
                self.u8(u8::from(*exclusive));
            }
            Op::BorrowExit(scope, name, exclusive) => {
                self.u8(29);
                self.u8(scope.tag());
                self.string(name);
                self.u8(u8::from(*exclusive));
            }
            Op::BeginEmit => self.u8(24),
            Op::EndEmit => self.u8(25),
            Op::Dup => self.u8(30),
            Op::MakeRecord(info) => {
                self.u8(31);
                self.type_info(info);
            }
            Op::MakeVariant(info, tag) => {
                self.u8(32);
                self.type_info(info);
                self.usize(*tag);
            }
            Op::GetField(name) => {
                self.u8(33);
                self.string(name);
            }
            Op::SetPath(path) => {
                self.u8(34);
                self.usize(path.len());
                for part in path {
                    self.string(part);
                }
            }
            Op::IsVariant(info, tag) => {
                self.u8(35);
                self.type_info(info);
                self.usize(*tag);
            }
            Op::Payload(index) => {
                self.u8(36);
                self.usize(*index);
            }
            Op::TryBegin(target) => {
                self.u8(37);
                self.usize(*target);
            }
            Op::TryEnd => self.u8(38),
            Op::Unwrap => self.u8(39),
            Op::MakeClosure(name, count) => {
                self.u8(40);
                self.string(name);
                self.usize(*count);
            }
            Op::CallValue(count, labels) => {
                self.u8(41);
                self.usize(*count);
                self.usize(labels.len());
                for label in labels {
                    match label {
                        Some(label) => {
                            self.u8(1);
                            self.string(label);
                        }
                        None => self.u8(0),
                    }
                }
            }
        }
    }

    fn function(&mut self, function: &Function) {
        self.usize(function.attrs.len());
        for attr in &function.attrs {
            self.string(&attr.name);
            match &attr.arg {
                Some(arg) => {
                    self.u8(1);
                    self.string(arg);
                }
                None => self.u8(0),
            }
        }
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
                if tag == 103 {
                    let name = self.string()?;
                    return Ok(Some(crate::types::user_type(&name)));
                }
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
            4 => Ok(Value::Sink),
            5..=11 => Err("capabilities, handles and aggregate values cannot appear as constants".to_string()),
            other => Err(format!("invalid value tag {other}")),
        }
    }

    fn binop(&mut self) -> R<BinOp> {
        let tag = self.u8()?;
        BinOp::from_tag(tag).ok_or_else(|| format!("invalid operator tag {tag}"))
    }

    fn fields(&mut self) -> R<Vec<crate::typedef::Field>> {
        let count = self.count(4)?;
        let mut list = Vec::with_capacity(count);
        for _ in 0..count {
            let name = self.name()?;
            let ty = self.opt_ty()?;
            let default = if self.flag()? { Some(self.value()?) } else { None };
            let storage = match self.u8()? {
                255 => None,
                tag => Some(crate::types::Scalar::from_tag(tag).ok_or_else(|| format!("invalid storage tag {tag}"))?),
            };
            list.push(crate::typedef::Field { name, ty, default, storage });
        }
        Ok(list)
    }

    fn type_info(&mut self) -> R<Rc<TypeInfo>> {
        let name = self.name()?;
        let body = match self.u8()? {
            0 => Body::Struct(self.fields()?),
            1 => {
                let count = self.count(4)?;
                let mut variants = Vec::with_capacity(count);
                for _ in 0..count {
                    let variant = self.name()?;
                    variants.push(crate::typedef::Variant { name: variant, fields: self.fields()? });
                }
                Body::Enum(variants)
            }
            other => return Err(format!("invalid type kind {other}")),
        };
        Ok(Rc::new(TypeInfo { name, body }))
    }

    fn tag_in(&mut self, info: &TypeInfo) -> R<usize> {
        let tag = self.index()?;
        if tag >= info.variants().len() {
            return Err(format!("variant {tag} is out of range for {}", info.name));
        }
        Ok(tag)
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
                let name = self.string()?;
                let native = Native::lookup(&name)
                    .ok_or_else(|| format!("bytecode calls native `{name}`, which this build does not provide"))?;
                Op::CallNative(native, self.index()?)
            }
            18 => Op::Spawn(self.name()?, self.index()?),
            19 => Op::Yield,
            20 => Op::Dispatch(self.flag()?),
            21 => Op::Out(self.index()?),
            22 => Op::Pop,
            23 => Op::Return,
            27 => Op::Move(self.scope()?, self.name()?),
            28 => {
                let (scope, name) = (self.scope()?, self.name()?);
                Op::BorrowEnter(scope, name, self.flag()?)
            }
            29 => {
                let (scope, name) = (self.scope()?, self.name()?);
                Op::BorrowExit(scope, name, self.flag()?)
            }
            24 => Op::BeginEmit,
            25 => Op::EndEmit,
            26 => {
                let length = self.count(4)?;
                let mut order = Vec::with_capacity(length);
                for _ in 0..length {
                    order.push(self.index()?);
                }
                Op::Permute(order)
            }
            30 => Op::Dup,
            31 => Op::MakeRecord(self.type_info()?),
            32 => {
                let info = self.type_info()?;
                let tag = self.tag_in(&info)?;
                Op::MakeVariant(info, tag)
            }
            33 => Op::GetField(self.name()?),
            34 => {
                let count = self.count(4)?;
                let mut path = Vec::with_capacity(count);
                for _ in 0..count {
                    path.push(self.name()?);
                }
                Op::SetPath(path)
            }
            35 => {
                let info = self.type_info()?;
                let tag = self.tag_in(&info)?;
                Op::IsVariant(info, tag)
            }
            36 => Op::Payload(self.index()?),
            37 => Op::TryBegin(self.index()?),
            38 => Op::TryEnd,
            39 => Op::Unwrap,
            40 => {
                let name = self.name()?;
                Op::MakeClosure(name, self.index()?)
            }
            41 => {
                let count = self.index()?;
                let labels = self.count(1)?;
                let mut list = Vec::with_capacity(labels);
                for _ in 0..labels {
                    list.push(if self.flag()? { Some(self.name()?) } else { None });
                }
                Op::CallValue(count, list)
            }
            other => return Err(format!("invalid opcode {other}")),
        })
    }

    fn function(&mut self) -> R<Function> {
        let attr_count = self.count(2)?;
        let mut attrs = Vec::with_capacity(attr_count);
        for _ in 0..attr_count {
            let name = self.name()?;
            let arg = if self.flag()? { Some(self.name()?) } else { None };
            attrs.push(crate::bytecode::Attr { name, arg });
        }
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
            attrs,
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

#[cfg(test)]
mod capability_tests {
    use super::*;
    use crate::host::WindowId;

    #[test]
    fn natives_are_stored_by_name() {
        let main = Function {
            attrs: Vec::new(),
            name: "<main>".into(),
            params: Vec::new(),
            ret: None,
            yields: false,
            code: vec![Op::CallNative(Native::lookup("eng::running").unwrap(), 0), Op::Pop, Op::Const(Value::Nil), Op::Return],
            spans: vec![Span::default(); 4],
        };
        let program = Program { main: Rc::new(main), functions: BTreeMap::new() };
        let bytes = encode(&program, None);
        assert!(bytes.windows(12).any(|window| window == b"eng::running"));
        let image = decode(&bytes).unwrap();
        assert!(matches!(image.program.main.code[0], Op::CallNative(native, 0) if native.name() == "eng::running"));
    }

    #[test]
    fn unknown_natives_are_rejected_when_decoding() {
        let main = Function {
            attrs: Vec::new(),
            name: "<main>".into(),
            params: Vec::new(),
            ret: None,
            yields: false,
            code: vec![Op::CallNative(Native::lookup("eng::running").unwrap(), 0), Op::Pop, Op::Const(Value::Nil), Op::Return],
            spans: vec![Span::default(); 4],
        };
        let program = Program { main: Rc::new(main), functions: BTreeMap::new() };
        let mut bytes = encode(&program, None);
        let at = bytes.windows(12).position(|window| window == b"eng::running").unwrap();
        bytes[at + 5] = b'x';
        let error = decode(&bytes).unwrap_err();
        assert!(error.contains("does not provide"), "{error}");
    }

    #[test]
    fn old_bytecode_versions_are_rejected() {
        let error = decode(b"FBC\x03rest").unwrap_err();
        assert!(error.contains("bad magic"), "{error}");
    }

    #[test]
    fn capability_constants_are_rejected_when_decoding() {
        let spans = vec![Span::default(); 4];
        let main = Function {
            attrs: Vec::new(),
            name: "<main>".into(),
            params: Vec::new(),
            ret: None,
            yields: false,
            code: vec![Op::Const(Value::Window(WindowId(1))), Op::Pop, Op::Const(Value::Nil), Op::Return],
            spans,
        };
        let program = Program { main: Rc::new(main), functions: BTreeMap::new() };
        let error = decode(&encode(&program, None)).unwrap_err();
        assert!(error.contains("capabilities"), "{error}");
    }
}
