use std::rc::Rc;

use crate::types::{BinOp, VKind};
use crate::value::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Lanes {
    F32x4([f32; 4]),
    I32x4([i32; 4]),
    F32x8([f32; 8]),
}

type R = Result<Value, String>;

pub fn nan_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() { a } else { b }
    } else if a < b {
        a
    } else {
        b
    }
}

pub fn nan_max(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() { b } else { a }
    } else if a > b {
        a
    } else {
        b
    }
}

fn shown(value: f32) -> String {
    if value == 0.0 { "0".into() } else { value.to_string() }
}

impl Lanes {
    pub fn kind(&self) -> VKind {
        match self {
            Lanes::F32x4(_) => VKind::F32x4,
            Lanes::I32x4(_) => VKind::I32x4,
            Lanes::F32x8(_) => VKind::F32x8,
        }
    }

    pub fn len(&self) -> usize {
        self.kind().lanes()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn get(&self, index: usize) -> f64 {
        match self {
            Lanes::F32x4(l) => f64::from(l[index]),
            Lanes::I32x4(l) => f64::from(l[index]),
            Lanes::F32x8(l) => f64::from(l[index]),
        }
    }

    pub fn show(&self) -> String {
        let items: Vec<String> = match self {
            Lanes::F32x4(l) => l.iter().map(|v| shown(*v)).collect(),
            Lanes::I32x4(l) => l.iter().map(i32::to_string).collect(),
            Lanes::F32x8(l) => l.iter().map(|v| shown(*v)).collect(),
        };
        format!("{}({})", self.kind().name(), items.join(", "))
    }

    pub fn negate(&self) -> Lanes {
        match self {
            Lanes::F32x4(l) => Lanes::F32x4(l.map(|v| -v)),
            Lanes::I32x4(l) => Lanes::I32x4(l.map(i32::wrapping_neg)),
            Lanes::F32x8(l) => Lanes::F32x8(l.map(|v| -v)),
        }
    }

    pub fn splat_like(&self, value: f64) -> Result<Lanes, String> {
        splat(self.kind(), value)
    }

    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Lanes::F32x4(l) => l.iter().flat_map(|v| v.to_le_bytes()).collect(),
            Lanes::I32x4(l) => l.iter().flat_map(|v| v.to_le_bytes()).collect(),
            Lanes::F32x8(l) => l.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }

    pub fn from_bytes(kind: VKind, bytes: &[u8]) -> Lanes {
        let word = |index: usize| [bytes[index * 4], bytes[index * 4 + 1], bytes[index * 4 + 2], bytes[index * 4 + 3]];
        match kind {
            VKind::F32x4 => Lanes::F32x4(std::array::from_fn(|i| f32::from_le_bytes(word(i)))),
            VKind::I32x4 => Lanes::I32x4(std::array::from_fn(|i| i32::from_le_bytes(word(i)))),
            VKind::F32x8 => Lanes::F32x8(std::array::from_fn(|i| f32::from_le_bytes(word(i)))),
        }
    }
}

pub fn whole_i32(value: f64) -> Result<i32, String> {
    if !value.is_finite() || value.fract() != 0.0 || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return Err(format!("{value} is not a whole number that fits an i32 lane"));
    }
    Ok(value as i32)
}

pub fn splat(kind: VKind, value: f64) -> Result<Lanes, String> {
    Ok(match kind {
        VKind::F32x4 => Lanes::F32x4([value as f32; 4]),
        VKind::I32x4 => Lanes::I32x4([whole_i32(value)?; 4]),
        VKind::F32x8 => Lanes::F32x8([value as f32; 8]),
    })
}

pub fn binary(op: BinOp, a: &Lanes, b: &Lanes) -> Result<Lanes, String> {
    let apply = |x: f32, y: f32| match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        _ => x / y,
    };
    Ok(match (a, b) {
        (Lanes::F32x4(x), Lanes::F32x4(y)) => Lanes::F32x4(std::array::from_fn(|i| apply(x[i], y[i]))),
        (Lanes::F32x8(x), Lanes::F32x8(y)) => Lanes::F32x8(std::array::from_fn(|i| apply(x[i], y[i]))),
        (Lanes::I32x4(x), Lanes::I32x4(y)) => {
            if op == BinOp::Div {
                return Err("`/` is not defined for i32x4; convert to f32x4 first".into());
            }
            Lanes::I32x4(std::array::from_fn(|i| match op {
                BinOp::Add => x[i].wrapping_add(y[i]),
                BinOp::Sub => x[i].wrapping_sub(y[i]),
                _ => x[i].wrapping_mul(y[i]),
            }))
        }
        _ => return Err(format!("cannot use `{op}` on {} and {}", a.kind().name(), b.kind().name())),
    })
}

fn vector(value: &Value, what: &str) -> Result<Rc<Lanes>, String> {
    match value {
        Value::Vec(lanes) => Ok(lanes.clone()),
        other => Err(format!("{what} must be a vector (f32x4, i32x4 or f32x8), got {}", other.ty())),
    }
}

fn number(args: &[Value], index: usize, name: &str) -> Result<f64, String> {
    match args.get(index) {
        Some(Value::Num(n)) => Ok(*n),
        Some(other) => Err(format!("`{name}` must be a number, got {}", other.ty())),
        None => Err(format!("missing argument `{name}`")),
    }
}

fn pair(args: &[Value], name: &str) -> Result<(Rc<Lanes>, Rc<Lanes>), String> {
    let a = vector(args.first().ok_or("missing first vector")?, "the first argument")?;
    let b = vector(args.get(1).ok_or("missing second vector")?, "the second argument")?;
    if a.kind() != b.kind() {
        return Err(format!("simd::{name}: both vectors must have the same type, got {} and {}", a.kind().name(), b.kind().name()));
    }
    Ok((a, b))
}

fn mapf(lanes: &Lanes, function: impl Fn(f32) -> f32) -> Result<Lanes, String> {
    Ok(match lanes {
        Lanes::F32x4(l) => Lanes::F32x4(l.map(function)),
        Lanes::F32x8(l) => Lanes::F32x8(l.map(function)),
        Lanes::I32x4(_) => return Err("this operation needs a float vector".into()),
    })
}

fn zipf(a: &Lanes, b: &Lanes, function: impl Fn(f32, f32) -> f32) -> Result<Lanes, String> {
    Ok(match (a, b) {
        (Lanes::F32x4(x), Lanes::F32x4(y)) => Lanes::F32x4(std::array::from_fn(|i| function(x[i], y[i]))),
        (Lanes::F32x8(x), Lanes::F32x8(y)) => Lanes::F32x8(std::array::from_fn(|i| function(x[i], y[i]))),
        _ => return Err("this operation needs two float vectors".into()),
    })
}

fn compare(a: &Lanes, b: &Lanes, name: &str) -> Result<Lanes, String> {
    let test = |ordering: Option<std::cmp::Ordering>| -> bool {
        use std::cmp::Ordering::*;
        match name {
            "lt" => ordering == Some(Less),
            "le" => matches!(ordering, Some(Less | Equal)),
            "gt" => ordering == Some(Greater),
            "ge" => matches!(ordering, Some(Greater | Equal)),
            _ => ordering == Some(Equal),
        }
    };
    let mask = |hit: bool| if hit { -1 } else { 0 };
    Ok(match (a, b) {
        (Lanes::F32x4(x), Lanes::F32x4(y)) => Lanes::I32x4(std::array::from_fn(|i| mask(test(x[i].partial_cmp(&y[i]))))),
        (Lanes::I32x4(x), Lanes::I32x4(y)) => Lanes::I32x4(std::array::from_fn(|i| mask(test(Some(x[i].cmp(&y[i])))))),
        _ => return Err(format!("simd::{name} compares f32x4 with f32x4 or i32x4 with i32x4")),
    })
}

fn lane_index(lanes: &Lanes, value: f64, name: &str) -> Result<usize, String> {
    if value.fract() != 0.0 || value < 0.0 || value >= lanes.len() as f64 {
        return Err(format!("simd::{name}: lane {value} is outside 0..{} of {}", lanes.len(), lanes.kind().name()));
    }
    Ok(value as usize)
}

fn make(items: &[f64], kind: VKind) -> Result<Lanes, String> {
    Ok(match kind {
        VKind::F32x4 => Lanes::F32x4([items[0] as f32, items[1] as f32, items[2] as f32, items[3] as f32]),
        VKind::I32x4 => Lanes::I32x4([whole_i32(items[0])?, whole_i32(items[1])?, whole_i32(items[2])?, whole_i32(items[3])?]),
        VKind::F32x8 => return Err("f32x8 is built from two f32x4 halves".into()),
    })
}

pub fn call(item: &str, args: &[Value]) -> R {
    let wrap = |lanes: Lanes| Ok(Value::Vec(Rc::new(lanes)));
    match item {
        "f32x4" | "i32x4" => {
            let kind = if item == "f32x4" { VKind::F32x4 } else { VKind::I32x4 };
            let items = [number(args, 0, "x")?, number(args, 1, "y")?, number(args, 2, "z")?, number(args, 3, "w")?];
            wrap(make(&items, kind)?)
        }
        "f32x8" => {
            let (low, high) = (vector(&args[0], "`low`")?, vector(&args[1], "`high`")?);
            match (&*low, &*high) {
                (Lanes::F32x4(a), Lanes::F32x4(b)) => wrap(Lanes::F32x8(std::array::from_fn(|i| if i < 4 { a[i] } else { b[i - 4] }))),
                _ => Err("simd::f32x8 joins two f32x4 vectors".into()),
            }
        }
        "low" | "high" => match &*vector(&args[0], "`vector`")? {
            Lanes::F32x8(l) => {
                let start = if item == "low" { 0 } else { 4 };
                wrap(Lanes::F32x4([l[start], l[start + 1], l[start + 2], l[start + 3]]))
            }
            other => Err(format!("simd::{item} takes an f32x8, got {}", other.kind().name())),
        },
        "splat_f32x4" => wrap(splat(VKind::F32x4, number(args, 0, "value")?)?),
        "splat_i32x4" => wrap(splat(VKind::I32x4, number(args, 0, "value")?)?),
        "splat_f32x8" => wrap(splat(VKind::F32x8, number(args, 0, "value")?)?),
        "lane" => {
            let lanes = vector(&args[0], "`vector`")?;
            let index = lane_index(&lanes, number(args, 1, "index")?, "lane")?;
            Ok(Value::Num(lanes.get(index)))
        }
        "with_lane" => {
            let lanes = vector(&args[0], "`vector`")?;
            let index = lane_index(&lanes, number(args, 1, "index")?, "with_lane")?;
            let value = number(args, 2, "value")?;
            wrap(match &*lanes {
                Lanes::F32x4(l) => Lanes::F32x4(std::array::from_fn(|i| if i == index { value as f32 } else { l[i] })),
                Lanes::F32x8(l) => Lanes::F32x8(std::array::from_fn(|i| if i == index { value as f32 } else { l[i] })),
                Lanes::I32x4(l) => {
                    let value = whole_i32(value)?;
                    Lanes::I32x4(std::array::from_fn(|i| if i == index { value } else { l[i] }))
                }
            })
        }
        "sum" | "dot" => {
            let lanes = if item == "dot" {
                let (a, b) = pair(args, "dot")?;
                match (&*a, &*b) {
                    (Lanes::I32x4(_), _) => return Err("simd::dot needs float vectors".into()),
                    _ => zipf(&a, &b, |x, y| x * y)?,
                }
            } else {
                (*vector(&args[0], "`vector`")?).clone()
            };
            Ok(Value::Num(match &lanes {
                Lanes::F32x4(l) => f64::from(((l[0] + l[1]) + (l[2] + l[3]) as f32) as f32),
                Lanes::F32x8(l) => f64::from((((l[0] + l[1]) + (l[2] + l[3])) + ((l[4] + l[5]) + (l[6] + l[7]))) as f32),
                Lanes::I32x4(l) => l.iter().map(|v| f64::from(*v)).sum(),
            }))
        }
        "min" | "max" => {
            let (a, b) = pair(args, item)?;
            let function: fn(f32, f32) -> f32 = if item == "min" { nan_min } else { nan_max };
            match (&*a, &*b) {
                (Lanes::I32x4(x), Lanes::I32x4(y)) => {
                    wrap(Lanes::I32x4(std::array::from_fn(|i| if item == "min" { x[i].min(y[i]) } else { x[i].max(y[i]) })))
                }
                _ => wrap(zipf(&a, &b, function)?),
            }
        }
        "abs" => match &*vector(&args[0], "`vector`")? {
            Lanes::I32x4(l) => wrap(Lanes::I32x4(l.map(i32::wrapping_abs))),
            other => wrap(mapf(other, f32::abs)?),
        },
        "sqrt" => wrap(mapf(&*vector(&args[0], "`vector`")?, f32::sqrt)?),
        "lt" | "le" | "gt" | "ge" | "eq" => {
            let (a, b) = pair(args, item)?;
            wrap(compare(&a, &b, item)?)
        }
        "select" => {
            let mask = vector(&args[0], "`mask`")?;
            let (yes, no) = {
                let (a, b) = (vector(&args[1], "`yes`")?, vector(&args[2], "`no`")?);
                if a.kind() != b.kind() {
                    return Err("simd::select: `yes` and `no` must have the same type".into());
                }
                (a, b)
            };
            let Lanes::I32x4(bits) = &*mask else { return Err("simd::select: `mask` must be an i32x4".into()) };
            wrap(match (&*yes, &*no) {
                (Lanes::F32x4(a), Lanes::F32x4(b)) => Lanes::F32x4(std::array::from_fn(|i| f32::from_bits((a[i].to_bits() & bits[i] as u32) | (b[i].to_bits() & !(bits[i] as u32))))),
                (Lanes::I32x4(a), Lanes::I32x4(b)) => Lanes::I32x4(std::array::from_fn(|i| (a[i] & bits[i]) | (b[i] & !bits[i]))),
                _ => return Err("simd::select works on four-lane vectors".into()),
            })
        }
        "shuffle" => {
            let lanes = vector(&args[0], "`vector`")?;
            let mask = number(args, 1, "mask")?;
            if mask.fract() != 0.0 || !(0.0..=255.0).contains(&mask) {
                return Err(format!("simd::shuffle: mask {mask} must be a whole number from 0 to 255 (two bits per lane)"));
            }
            let mask = mask as u32;
            let pick = |lane: usize| ((mask >> (2 * lane)) & 3) as usize;
            wrap(match &*lanes {
                Lanes::F32x4(l) => Lanes::F32x4(std::array::from_fn(|i| l[pick(i)])),
                Lanes::I32x4(l) => Lanes::I32x4(std::array::from_fn(|i| l[pick(i)])),
                Lanes::F32x8(_) => return Err("simd::shuffle works on four-lane vectors".into()),
            })
        }
        "to_f32x4" => match &*vector(&args[0], "`vector`")? {
            Lanes::I32x4(l) => wrap(Lanes::F32x4(l.map(|v| v as f32))),
            other => Err(format!("simd::to_f32x4 takes an i32x4, got {}", other.kind().name())),
        },
        "to_i32x4" => match &*vector(&args[0], "`vector`")? {
            Lanes::F32x4(l) => wrap(Lanes::I32x4(l.map(|v| v as i32))),
            other => Err(format!("simd::to_i32x4 takes an f32x4, got {}", other.kind().name())),
        },
        "band" | "bor" | "bxor" => {
            let (a, b) = pair(args, item)?;
            match (&*a, &*b) {
                (Lanes::I32x4(x), Lanes::I32x4(y)) => wrap(Lanes::I32x4(std::array::from_fn(|i| match item {
                    "band" => x[i] & y[i],
                    "bor" => x[i] | y[i],
                    _ => x[i] ^ y[i],
                }))),
                _ => Err(format!("simd::{item} needs i32x4 vectors")),
            }
        }
        "shl" | "shr" => {
            let lanes = vector(&args[0], "`vector`")?;
            let bits = number(args, 1, "bits")?;
            if bits.fract() != 0.0 || !(0.0..32.0).contains(&bits) {
                return Err(format!("simd::{item}: shift {bits} must be a whole number from 0 to 31"));
            }
            match &*lanes {
                Lanes::I32x4(l) => wrap(Lanes::I32x4(l.map(|v| if item == "shl" { v << bits as u32 } else { v >> bits as u32 }))),
                other => Err(format!("simd::{item} needs an i32x4, got {}", other.kind().name())),
            }
        }
        other => Err(format!("unknown native function 'simd::{other}'")),
    }
}
