use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;

use crate::bytecode::{Function, Name};
use crate::host::state::{self as host_state, State, EXIT_PREFIX};
use crate::host::Fs;
use crate::jit::{Ctx, Jit, FAULT_MESSAGE};
use crate::natives::{self, Native};
use crate::simd::Lanes;
use crate::typedef::{result_info, TypeInfo};
use crate::types::{BinOp, Ty, VKind};
use crate::value::{eval_binary, eval_neg, show, truth, Closure, Record, Value, VariantValue};

pub struct Host<'a> {
    pub state: &'a mut State,
    pub out: &'a mut dyn Write,
    pub functions: &'a HashMap<Name, Rc<Function>>,
    pub base: &'a Path,
    pub fs: &'a mut Fs,
}

#[derive(Clone, Debug)]
pub enum Site {
    Argument { index: usize, function: Name, ty: Ty },
    Store { name: Name, ty: Ty },
    Return { function: Name, ty: Ty },
}

impl Site {
    fn type_of(&self) -> Ty {
        match self {
            Site::Argument { ty, .. } | Site::Store { ty, .. } | Site::Return { ty, .. } => *ty,
        }
    }

    pub fn message(&self, value: &Value) -> String {
        match self {
            Site::Argument { index, function, ty } => {
                format!("argument {} of {function} must be $[{ty}], got {} ({})", index + 1, value.ty(), show(value))
            }
            Site::Store { name, ty } => format!("${name} is $[{ty}], cannot hold {} ({})", value.ty(), show(value)),
            Site::Return { function, ty } => {
                format!("{function} returned {} ({}) but is declared to return $[{ty}]", value.ty(), show(value))
            }
        }
    }
}

#[derive(Default)]
pub struct Tables {
    pub constants: Vec<Value>,
    pub infos: Vec<Rc<TypeInfo>>,
    pub names: Vec<Name>,
    pub paths: Vec<Vec<Name>>,
    pub labels: Vec<Vec<Option<Name>>>,
    pub sites: Vec<Site>,
    pub natives: Vec<Native>,
    pub binops: Vec<BinOp>,
    pub cell_names: Vec<Name>,
}

impl Tables {
    pub fn constant(&mut self, value: Value) -> u32 {
        match self.constants.iter().position(|known| *known == value && std::mem::discriminant(known) == std::mem::discriminant(&value)) {
            Some(index) => index as u32,
            None => {
                self.constants.push(value);
                (self.constants.len() - 1) as u32
            }
        }
    }

    pub fn info(&mut self, info: &Rc<TypeInfo>) -> u32 {
        match self.infos.iter().position(|known| Rc::ptr_eq(known, info) || **known == **info) {
            Some(index) => index as u32,
            None => {
                self.infos.push(info.clone());
                (self.infos.len() - 1) as u32
            }
        }
    }

    pub fn name(&mut self, name: &Name) -> u32 {
        match self.names.iter().position(|known| known == name) {
            Some(index) => index as u32,
            None => {
                self.names.push(name.clone());
                (self.names.len() - 1) as u32
            }
        }
    }

    pub fn path(&mut self, path: &[Name]) -> u32 {
        self.paths.push(path.to_vec());
        (self.paths.len() - 1) as u32
    }

    pub fn label_set(&mut self, labels: &[Option<Name>]) -> u32 {
        self.labels.push(labels.to_vec());
        (self.labels.len() - 1) as u32
    }

    pub fn site(&mut self, site: Site) -> u32 {
        self.sites.push(site);
        (self.sites.len() - 1) as u32
    }

    pub fn native(&mut self, native: Native) -> u32 {
        match self.natives.iter().position(|known| *known == native) {
            Some(index) => index as u32,
            None => {
                self.natives.push(native);
                (self.natives.len() - 1) as u32
            }
        }
    }

    pub fn binop(&mut self, op: BinOp) -> u32 {
        match self.binops.iter().position(|known| *known == op) {
            Some(index) => index as u32,
            None => {
                self.binops.push(op);
                (self.binops.len() - 1) as u32
            }
        }
    }
}

#[derive(Default)]
pub struct Heap {
    slots: Vec<Option<Value>>,
    free: Vec<u32>,
    pub error: Option<String>,
    pub declared: Vec<Option<Ty>>,
}

impl Heap {
    pub fn alloc(&mut self, value: Value) -> i64 {
        match self.free.pop() {
            Some(index) => {
                self.slots[index as usize] = Some(value);
                i64::from(index) + 1
            }
            None => {
                self.slots.push(Some(value));
                self.slots.len() as i64
            }
        }
    }

    pub fn get(&self, handle: i64) -> Option<&Value> {
        self.slots.get((handle - 1) as usize)?.as_ref()
    }

    pub fn take(&mut self, handle: i64) -> Option<Value> {
        let index = usize::try_from(handle - 1).ok()?;
        let value = self.slots.get_mut(index)?.take();
        if value.is_some() {
            self.free.push(index as u32);
        }
        value
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.error = None;
        self.declared.clear();
    }
}

fn parts<'a>(ctx: *mut Ctx) -> (&'a mut Ctx, &'a mut Heap, &'a Tables) {
    unsafe {
        let ctx = &mut *ctx;
        let heap = &mut *ctx.heap;
        let tables = &*ctx.tables;
        (ctx, heap, tables)
    }
}

fn fail(ctx: &mut Ctx, heap: &mut Heap, message: String) {
    heap.error = Some(message);
    ctx.fault = FAULT_MESSAGE;
}

fn value_of(heap: &mut Heap, handle: i64) -> Value {
    heap.take(handle).unwrap_or(Value::Nil)
}

fn values_of(heap: &mut Heap, argv: *const i64, count: u32) -> Vec<Value> {
    (0..count as usize).map(|index| value_of(heap, unsafe { *argv.add(index) })).collect()
}

pub extern "C" fn h_const(ctx: *mut Ctx, index: u32) -> i64 {
    let (_, heap, tables) = parts(ctx);
    heap.alloc(tables.constants[index as usize].clone())
}

pub extern "C" fn h_num(ctx: *mut Ctx, value: f64) -> i64 {
    let (_, heap, _) = parts(ctx);
    heap.alloc(Value::Num(value))
}

pub extern "C" fn h_bool(ctx: *mut Ctx, value: u32) -> i64 {
    let (_, heap, _) = parts(ctx);
    heap.alloc(Value::Bool(value & 0xFF != 0))
}

pub extern "C" fn h_vec(ctx: *mut Ctx, kind: u32, bytes: *const u8) -> i64 {
    let (_, heap, _) = parts(ctx);
    let (kind, width) = match kind {
        0 => (VKind::F32x4, 16),
        1 => (VKind::I32x4, 16),
        _ => (VKind::F32x8, 32),
    };
    let data = unsafe { std::slice::from_raw_parts(bytes, width) };
    heap.alloc(Value::Vec(Rc::new(Lanes::from_bytes(kind, data))))
}

pub extern "C" fn h_clone(ctx: *mut Ctx, handle: i64) -> i64 {
    let (_, heap, _) = parts(ctx);
    match heap.get(handle).cloned() {
        Some(value) => heap.alloc(value),
        None => 0,
    }
}

pub extern "C" fn h_drop(ctx: *mut Ctx, handle: i64) {
    if handle != 0 {
        let (_, heap, _) = parts(ctx);
        heap.take(handle);
    }
}

pub extern "C" fn h_binary(ctx: *mut Ctx, op: u32, a: i64, b: i64) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let right = value_of(heap, b);
    let left = value_of(heap, a);
    match eval_binary(tables.binops[op as usize], left, right) {
        Ok(value) => heap.alloc(value),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

pub extern "C" fn h_neg(ctx: *mut Ctx, a: i64) -> i64 {
    let (c, heap, _) = parts(ctx);
    let value = value_of(heap, a);
    match eval_neg(value) {
        Ok(value) => heap.alloc(value),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

pub extern "C" fn h_truth(ctx: *mut Ctx, a: i64) -> u32 {
    let (c, heap, _) = parts(ctx);
    let value = value_of(heap, a);
    match truth(value) {
        Ok(flag) => u32::from(flag),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

pub extern "C" fn h_is_false(ctx: *mut Ctx, a: i64) -> u32 {
    let (_, heap, _) = parts(ctx);
    u32::from(value_of(heap, a) == Value::Bool(false))
}

pub extern "C" fn h_check(ctx: *mut Ctx, handle: i64, site: u32) {
    let (c, heap, tables) = parts(ctx);
    let site = &tables.sites[site as usize];
    let ty = site.type_of();
    let Some(value) = heap.get(handle) else { return };
    if !value.fits(ty) {
        let message = site.message(value);
        fail(c, heap, message);
    }
}

pub extern "C" fn h_check_global(ctx: *mut Ctx, handle: i64, cell: u32) {
    let (c, heap, tables) = parts(ctx);
    let Some(Some(ty)) = heap.declared.get(cell as usize).copied() else { return };
    let Some(value) = heap.get(handle) else { return };
    if !value.fits(ty) {
        let message = Site::Store { name: tables.cell_names[cell as usize].clone(), ty }.message(value);
        fail(c, heap, message);
    }
}

pub extern "C" fn h_unbox_num(ctx: *mut Ctx, handle: i64, site: u32) -> f64 {
    let (c, heap, tables) = parts(ctx);
    match value_of(heap, handle) {
        Value::Num(n) => n,
        other => {
            fail(c, heap, tables.sites[site as usize].message(&other));
            0.0
        }
    }
}

pub extern "C" fn h_unbox_bool(ctx: *mut Ctx, handle: i64, site: u32) -> u32 {
    let (c, heap, tables) = parts(ctx);
    match value_of(heap, handle) {
        Value::Bool(flag) => u32::from(flag),
        other => {
            fail(c, heap, tables.sites[site as usize].message(&other));
            0
        }
    }
}

pub extern "C" fn h_native(ctx: *mut Ctx, index: u32, argv: *const i64, count: u32) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let native = tables.natives[index as usize];
    let args = values_of(heap, argv, count);
    let host = unsafe { &mut *(c.host as *mut Host<'static>) };
    let result = natives::check_args(native, &args).and_then(|()| {
        if host_state::handles(native) {
            let mut inner = host_state::Ctx { out: &mut *host.out, functions: host.functions, base: host.base, fs: &mut *host.fs };
            host.state.call(native, args, &mut inner)
        } else if native.is_fs() {
            crate::host::call::call_fs(host.fs, native, args, host.base)
        } else {
            natives::call(native, args)
        }
    });
    match result {
        Ok(value) => heap.alloc(value),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

fn check_fields(owner: &str, specs: &[crate::typedef::Field], values: &[Value]) -> Result<(), String> {
    for (spec, value) in specs.iter().zip(values) {
        if let Some(ty) = spec.ty {
            if !value.fits(ty) {
                return Err(format!("field {} of {owner} must be $[{ty}], got {} ({})", spec.name, value.ty(), show(value)));
            }
        }
    }
    Ok(())
}

pub extern "C" fn h_make_record(ctx: *mut Ctx, info: u32, argv: *const i64, count: u32) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let info = tables.infos[info as usize].clone();
    let fields = values_of(heap, argv, count);
    match check_fields(&info.name, info.fields(), &fields) {
        Ok(()) => heap.alloc(Value::Record(Rc::new(Record { info, fields }))),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

pub extern "C" fn h_make_variant(ctx: *mut Ctx, info: u32, tag: u32, argv: *const i64, count: u32) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let info = tables.infos[info as usize].clone();
    let fields = values_of(heap, argv, count);
    let spec = &info.variants()[tag as usize];
    match check_fields(&format!("{}::{}", info.name, spec.name), &spec.fields, &fields) {
        Ok(()) => heap.alloc(Value::Variant(Rc::new(VariantValue { info: info.clone(), tag: tag as usize, fields }))),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

pub extern "C" fn h_get_field(ctx: *mut Ctx, handle: i64, name: u32) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let name = &tables.names[name as usize];
    let value = value_of(heap, handle);
    let found = match &value {
        Value::Record(record) => record.info.fields().iter().position(|field| *field.name == **name).map(|index| record.fields[index].clone()),
        Value::Variant(variant) => variant.info.variants()[variant.tag].fields.iter().position(|field| *field.name == **name).map(|index| variant.fields[index].clone()),
        other => {
            fail(c, heap, format!("cannot read field .{name} of {}", other.ty()));
            return 0;
        }
    };
    match found {
        Some(value) => heap.alloc(value),
        None => {
            fail(c, heap, format!("{} has no field .{name}", value.ty()));
            0
        }
    }
}

fn set_path(root: Value, path: &[Name], value: Value) -> Result<Value, String> {
    let Value::Record(shared) = root else {
        return Err(format!("cannot assign field .{} of {}", path[0], root.ty()));
    };
    let mut record = Rc::try_unwrap(shared).unwrap_or_else(|shared| (*shared).clone());
    let Some(index) = record.info.fields().iter().position(|field| *field.name == *path[0]) else {
        return Err(format!("{} has no field .{}", record.info.name, path[0]));
    };
    if path.len() == 1 {
        if let Some(ty) = record.info.fields()[index].ty {
            if !value.fits(ty) {
                return Err(format!("field {} of {} must be $[{ty}], got {} ({})", path[0], record.info.name, value.ty(), show(&value)));
            }
        }
        record.fields[index] = value;
    } else {
        let inner = std::mem::replace(&mut record.fields[index], Value::Nil);
        record.fields[index] = set_path(inner, &path[1..], value)?;
    }
    Ok(Value::Record(Rc::new(record)))
}

pub extern "C" fn h_set_path(ctx: *mut Ctx, root: i64, value: i64, path: u32) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let root = value_of(heap, root);
    let value = value_of(heap, value);
    match set_path(root, &tables.paths[path as usize], value) {
        Ok(value) => heap.alloc(value),
        Err(message) => {
            fail(c, heap, message);
            0
        }
    }
}

pub extern "C" fn h_is_variant(ctx: *mut Ctx, handle: i64, info: u32, tag: u32) -> u32 {
    let (_, heap, tables) = parts(ctx);
    let info = &tables.infos[info as usize];
    let value = value_of(heap, handle);
    u32::from(matches!(&value, Value::Variant(found) if found.info.name == info.name && found.tag == tag as usize))
}

pub extern "C" fn h_payload(ctx: *mut Ctx, handle: i64, index: u32) -> i64 {
    let (c, heap, _) = parts(ctx);
    match value_of(heap, handle) {
        Value::Variant(variant) => match variant.fields.get(index as usize).cloned() {
            Some(value) => heap.alloc(value),
            None => {
                fail(c, heap, "payload index out of range".into());
                0
            }
        },
        other => {
            fail(c, heap, format!("cannot take the payload of {}", other.ty()));
            0
        }
    }
}

pub extern "C" fn h_unwrap(ctx: *mut Ctx, handle: i64) -> i64 {
    let (c, heap, _) = parts(ctx);
    let value = value_of(heap, handle);
    let Value::Variant(variant) = &value else {
        fail(c, heap, format!("`try` needs a result, got {}", value.ty()));
        return 0;
    };
    if &*variant.info.name != "result" {
        fail(c, heap, format!("`try` needs a result, got {}", value.ty()));
        return 0;
    }
    if variant.tag == 0 {
        let inner = variant.fields[0].clone();
        heap.alloc(inner)
    } else {
        -heap.alloc(value)
    }
}

pub extern "C" fn h_catch(ctx: *mut Ctx) -> i64 {
    let (c, heap, _) = parts(ctx);
    let message = match c.fault {
        FAULT_MESSAGE => heap.error.take().unwrap_or_default(),
        _ => crate::jit::fault_text(c),
    };
    if message.starts_with(EXIT_PREFIX) {
        heap.error = Some(message);
        c.fault = FAULT_MESSAGE;
        return 0;
    }
    c.fault = 0;
    c.trace_len = 0;
    heap.alloc(Value::Variant(Rc::new(VariantValue { info: result_info(), tag: 1, fields: vec![Value::Text(message.as_str().into())] })))
}

pub extern "C" fn h_closure(ctx: *mut Ctx, name: u32, argv: *const i64, count: u32) -> i64 {
    let (_, heap, tables) = parts(ctx);
    let captured = values_of(heap, argv, count);
    heap.alloc(Value::Func(Rc::new(Closure { name: tables.names[name as usize].clone(), captured })))
}

pub extern "C" fn h_call_value(ctx: *mut Ctx, callee: i64, argv: *const i64, count: u32, labels: u32) -> i64 {
    let (c, heap, tables) = parts(ctx);
    let provided = values_of(heap, argv, count);
    let callee = value_of(heap, callee);
    let host = unsafe { &mut *(c.host as *mut Host<'static>) };
    let jit = unsafe { &mut *c.jit };
    match call_value(jit, host, callee, provided, &tables.labels[labels as usize]) {
        Ok(Some(value)) => heap.alloc(value),
        Ok(None) => 0,
        Err(message) => {
            if c.fault == 0 {
                fail(c, heap, message);
            }
            0
        }
    }
}

fn call_value(jit: &mut Jit, host: &mut Host<'_>, callee: Value, provided: Vec<Value>, labels: &[Option<Name>]) -> Result<Option<Value>, String> {
    let Value::Func(closure) = callee else {
        return Err(format!("cannot call a value of type {}", callee.ty()));
    };
    let function = host.functions.get(&closure.name).cloned().ok_or_else(|| format!("{} is not defined", closure.name))?;
    let skip = closure.captured.len();
    let declared = function.params.len() - skip;
    let mut ordered: Vec<Option<Value>> = vec![None; declared];
    let mut next = 0;
    for (value, label) in provided.into_iter().zip(labels) {
        let index = match label {
            None => {
                next += 1;
                next - 1
            }
            Some(label) => function.params[skip..]
                .iter()
                .position(|param| *param.name == **label)
                .ok_or_else(|| format!("{} has no parameter ${label}", closure.name))?,
        };
        if index >= declared {
            return Err(format!("{} takes {declared} argument(s)", closure.name));
        }
        if ordered[index].replace(value).is_some() {
            return Err(format!("argument ${} of {} is given twice", function.params[skip + index].name, closure.name));
        }
    }
    let mut args: Vec<Value> = closure.captured.to_vec();
    for (index, value) in ordered.into_iter().enumerate() {
        args.push(value.ok_or_else(|| format!("{} needs an argument for ${}", closure.name, function.params[skip + index].name))?);
    }
    jit.invoke(&closure.name, args, host).map(Some)
}

pub type Row = (&'static str, *const u8, Vec<cranelift_codegen::ir::Type>, Option<cranelift_codegen::ir::Type>);

pub fn table() -> Vec<Row> {
    use cranelift_codegen::ir::types::{F64, I32, I64};
    vec![
        ("h_const", h_const as *const u8, vec![I32], Some(I64)),
        ("h_num", h_num as *const u8, vec![F64], Some(I64)),
        ("h_bool", h_bool as *const u8, vec![I32], Some(I64)),
        ("h_vec", h_vec as *const u8, vec![I32, I64], Some(I64)),
        ("h_clone", h_clone as *const u8, vec![I64], Some(I64)),
        ("h_drop", h_drop as *const u8, vec![I64], None),
        ("h_binary", h_binary as *const u8, vec![I32, I64, I64], Some(I64)),
        ("h_neg", h_neg as *const u8, vec![I64], Some(I64)),
        ("h_truth", h_truth as *const u8, vec![I64], Some(I32)),
        ("h_is_false", h_is_false as *const u8, vec![I64], Some(I32)),
        ("h_check", h_check as *const u8, vec![I64, I32], None),
        ("h_check_global", h_check_global as *const u8, vec![I64, I32], None),
        ("h_unbox_num", h_unbox_num as *const u8, vec![I64, I32], Some(F64)),
        ("h_unbox_bool", h_unbox_bool as *const u8, vec![I64, I32], Some(I32)),
        ("h_native", h_native as *const u8, vec![I32, I64, I32], Some(I64)),
        ("h_make_record", h_make_record as *const u8, vec![I32, I64, I32], Some(I64)),
        ("h_make_variant", h_make_variant as *const u8, vec![I32, I32, I64, I32], Some(I64)),
        ("h_get_field", h_get_field as *const u8, vec![I64, I32], Some(I64)),
        ("h_set_path", h_set_path as *const u8, vec![I64, I64, I32], Some(I64)),
        ("h_is_variant", h_is_variant as *const u8, vec![I64, I32, I32], Some(I32)),
        ("h_payload", h_payload as *const u8, vec![I64, I32], Some(I64)),
        ("h_unwrap", h_unwrap as *const u8, vec![I64], Some(I64)),
        ("h_catch", h_catch as *const u8, vec![], Some(I64)),
        ("h_closure", h_closure as *const u8, vec![I32, I64, I32], Some(I64)),
        ("h_call_value", h_call_value as *const u8, vec![I64, I64, I32, I32], Some(I64)),
    ]
}

#[doc(hidden)]
pub fn with_detached<R>(f: impl FnOnce(&mut Host<'_>) -> R) -> R {
    let mut state = State::default();
    let mut fs = Fs::default();
    let mut out: Vec<u8> = Vec::new();
    let functions: HashMap<Name, Rc<Function>> = HashMap::new();
    let base = std::path::PathBuf::new();
    let mut host = Host { state: &mut state, out: &mut out, functions: &functions, base: &base, fs: &mut fs };
    f(&mut host)
}
