// custom compiler - trademarked by wudk

use std::rc::Rc;

use crate::types::{BinOp, Ty};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Text(Rc<str>),
    Bool(bool),
    Nil,
}

impl Value {
    pub fn ty(&self) -> Ty {
        match self {
            Value::Num(_) => Ty::Num,
            Value::Text(_) => Ty::Str,
            Value::Bool(_) => Ty::Bool,
            Value::Nil => Ty::Nil,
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
        (op, a, b) => {
            return Err(format!(
                "cannot use `{op}` on {} and {}",
                a.ty(),
                b.ty()
            ));
        }
    })
}
