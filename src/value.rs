// custom compiler - trademarked by wudk

use std::rc::Rc;

use crate::host::{DirId, LibId, WindowId};
use crate::bytecode::Name;
use crate::simd::Lanes;
use crate::typedef::TypeInfo;
use crate::types::{BinOp, HKind, Ty};

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub info: Rc<TypeInfo>,
    pub fields: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VariantValue {
    pub info: Rc<TypeInfo>,
    pub tag: usize,
    pub fields: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Closure {
    pub name: Name,
    pub captured: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Text(Rc<str>),
    Bool(bool),
    Nil,
    Sink,
    Window(WindowId),
    Frame { window: WindowId, serial: u64 },
    Lib(LibId),
    Dir(DirId),
    Handle(HKind, u32),
    Vec(Rc<Lanes>),
    Record(Rc<Record>),
    Variant(Rc<VariantValue>),
    Func(Rc<Closure>),
}

impl Value {
    pub fn ty(&self) -> Ty {
        match self {
            Value::Num(_) => Ty::Num,
            Value::Text(_) => Ty::Str,
            Value::Bool(_) => Ty::Bool,
            Value::Nil => Ty::Nil,
            Value::Sink => Ty::Sink,
            Value::Window(_) => Ty::Window,
            Value::Frame { .. } => Ty::Frame,
            Value::Lib(_) => Ty::Lib,
            Value::Dir(_) => Ty::Dir,
            Value::Handle(kind, _) => Ty::Handle(*kind),
            Value::Vec(lanes) => Ty::Vec(lanes.kind()),
            Value::Record(record) => record.info.ty(),
            Value::Variant(variant) => variant.info.ty(),
            Value::Func(_) => Ty::Func,
        }
    }

    pub fn fits(&self, ty: Ty) -> bool {
        ty == Ty::Any || self.ty() == ty
    }
}

pub fn show(value: &Value) -> String {
    match value {
        Value::Num(n) if *n == 0.0 => "0".into(),
        Value::Num(n) => n.to_string(),
        Value::Text(t) => t.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Nil => "nil".into(),
        Value::Sink => "<sink capability>".into(),
        Value::Window(id) => format!("<window #{}>", id.index()),
        Value::Frame { window, serial } => format!("<frame #{serial} of window #{}>", window.index()),
        Value::Lib(id) => format!("<library #{}>", id.index()),
        Value::Dir(id) => format!("<directory #{}>", id.index()),
        Value::Handle(kind, id) => format!("<{} #{id}>", kind.name()),
        Value::Vec(lanes) => lanes.show(),
        Value::Record(record) => {
            let fields = record.info.fields().iter().zip(&record.fields).map(|(field, value)| format!("{}: {}", field.name, show_literal(value))).collect::<Vec<_>>();
            format!("{}({})", record.info.name, fields.join(", "))
        }
        Value::Variant(variant) => {
            let spec = &variant.info.variants()[variant.tag];
            if spec.fields.is_empty() {
                return format!("{}::{}", variant.info.name, spec.name);
            }
            let fields = spec.fields.iter().zip(&variant.fields).map(|(field, value)| format!("{}: {}", field.name, show_literal(value))).collect::<Vec<_>>();
            format!("{}::{}({})", variant.info.name, spec.name, fields.join(", "))
        }
        Value::Func(closure) => format!("<function {}>", closure.name),
    }
}

pub fn show_literal(value: &Value) -> String {
    match value {
        Value::Text(t) => format!("{:?}", t.as_ref()),
        other => show(other),
    }
}

pub fn truth(value: Value) -> Result<bool, String> {
    match value {
        Value::Bool(b) => Ok(b),
        other => Err(format!(
            "expected a bool check, got {} ({})",
            other.ty(),
            show(&other)
        )),
    }
}

pub fn number(value: Value) -> Result<f64, String> {
    match value {
        Value::Num(n) => Ok(n),
        other => Err(format!(
            "expected a number, got {} ({})",
            other.ty(),
            show(&other)
        )),
    }
}

pub fn eval_neg(value: Value) -> Result<Value, String> {
    match value {
        Value::Num(n) => Ok(Value::Num(-n)),
        Value::Vec(lanes) => Ok(Value::Vec(Rc::new(lanes.negate()))),
        other => Err(format!("cannot negate {}", other.ty())),
    }
}

pub fn eval_binary(op: BinOp, a: Value, b: Value) -> Result<Value, String> {
    use Value::{Bool, Num, Text};
    Ok(match (op, a, b) {
        (BinOp::Eq, a, b) => Bool(a == b),
        (BinOp::Ne, a, b) => Bool(a != b),
        (BinOp::Coalesce, Value::Nil, b) => b,
        (BinOp::Coalesce, a, _) => a,
        (BinOp::And, Bool(a), Bool(b)) => Bool(a && b),
        (BinOp::Or, Bool(a), Bool(b)) => Bool(a || b),
        (BinOp::Add, Text(a), Text(b)) => Text(format!("{a}{b}").into()),
        (BinOp::Div | BinOp::FloorDiv | BinOp::Mod, Num(_), Num(b)) if b == 0.0 => {
            return Err("division by zero".into());
        }
        (BinOp::Add, Num(a), Num(b)) => Num(a + b),
        (BinOp::Sub, Num(a), Num(b)) => Num(a - b),
        (BinOp::Mul, Num(a), Num(b)) => Num(a * b),
        (BinOp::Div, Num(a), Num(b)) => Num(a / b),
        (BinOp::FloorDiv, Num(a), Num(b)) => Num((a / b).floor()),
        (BinOp::Mod, Num(a), Num(b)) => Num(a % b),
        (BinOp::Pow, Num(a), Num(b)) => Num(a.powf(b)),
        (BinOp::Lt, Num(a), Num(b)) => Bool(a < b),
        (BinOp::Gt, Num(a), Num(b)) => Bool(a > b),
        (BinOp::Le, Num(a), Num(b)) => Bool(a <= b),
        (BinOp::Ge, Num(a), Num(b)) => Bool(a >= b),
        (op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), Value::Vec(a), Value::Vec(b)) => Value::Vec(Rc::new(crate::simd::binary(op, &a, &b)?)),
        (op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), Value::Vec(a), Num(n)) => {
            let b = a.splat_like(n)?;
            Value::Vec(Rc::new(crate::simd::binary(op, &a, &b)?))
        }
        (op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), Num(n), Value::Vec(b)) => {
            let a = b.splat_like(n)?;
            Value::Vec(Rc::new(crate::simd::binary(op, &a, &b)?))
        }
        (op, a, b) => {
            return Err(format!(
                "cannot use `{op}` on {} and {}",
                a.ty(),
                b.ty()
            ));
        }
    })
}
