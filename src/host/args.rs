use crate::types::HKind;
use crate::value::Value;

pub const EXACT: f64 = 9_007_199_254_740_992.0;

pub fn num(args: &[Value], index: usize) -> Result<f64, String> {
    match args.get(index) {
        Some(Value::Num(n)) => Ok(*n),
        _ => Err(format!("argument {} must be a number", index + 1)),
    }
}

pub fn int(args: &[Value], index: usize) -> Result<i64, String> {
    let n = num(args, index)?;
    if !n.is_finite() || n.fract() != 0.0 || n.abs() > EXACT {
        return Err(format!("argument {} must be a whole number within ±2^53, got {n}", index + 1));
    }
    Ok(n as i64)
}

pub fn uint(args: &[Value], index: usize) -> Result<u64, String> {
    let n = int(args, index)?;
    u64::try_from(n).map_err(|_| format!("argument {} must not be negative, got {n}", index + 1))
}

pub fn size(args: &[Value], index: usize) -> Result<usize, String> {
    uint(args, index).map(|n| n as usize)
}

pub fn text(args: &[Value], index: usize) -> Result<&str, String> {
    match args.get(index) {
        Some(Value::Text(t)) => Ok(t),
        _ => Err(format!("argument {} must be a string", index + 1)),
    }
}

pub fn flag(args: &[Value], index: usize) -> Result<bool, String> {
    match args.get(index) {
        Some(Value::Bool(b)) => Ok(*b),
        _ => Err(format!("argument {} must be a bool", index + 1)),
    }
}

pub fn handle(args: &[Value], index: usize, kind: HKind) -> Result<u32, String> {
    match args.get(index) {
        Some(Value::Handle(found, id)) if *found == kind => Ok(*id),
        _ => Err(format!("argument {} must be a {}", index + 1, kind.name())),
    }
}

pub fn string(value: impl Into<String>) -> Value {
    Value::Text(value.into().into())
}

pub fn index(value: usize) -> Value {
    Value::Num(value as f64)
}
