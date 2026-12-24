use std::collections::HashMap;
use std::rc::Rc;

use super::args::{handle, num, size, string, text};
use super::raw::Raw;
use super::state::Slab;
use crate::simd::Lanes;
use crate::types::{HKind, VKind};
use crate::value::Value;

type R = Result<Value, String>;

const NONE: u32 = u32::MAX;
const SLOT_BITS: u32 = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Elem {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    F32,
    F64,
    F32x4,
    I32x4,
}

impl Elem {
    fn parse(name: &str) -> Result<Elem, String> {
        Ok(match name {
            "u8" => Elem::U8,
            "i8" => Elem::I8,
            "u16" => Elem::U16,
            "i16" => Elem::I16,
            "u32" => Elem::U32,
            "i32" => Elem::I32,
            "u64" => Elem::U64,
            "i64" => Elem::I64,
            "f32" => Elem::F32,
            "f64" => Elem::F64,
            "f32x4" => Elem::F32x4,
            "i32x4" => Elem::I32x4,
            other => return Err(format!("rack: unknown column type `{other}`; use u8 i8 u16 i16 u32 i32 u64 i64 f32 f64 f32x4 i32x4")),
        })
    }

    fn size(self) -> usize {
        match self {
            Elem::U8 | Elem::I8 => 1,
            Elem::U16 | Elem::I16 => 2,
            Elem::U32 | Elem::I32 | Elem::F32 => 4,
            Elem::U64 | Elem::I64 | Elem::F64 => 8,
            Elem::F32x4 | Elem::I32x4 => 16,
        }
    }
}

struct Column {
    name: String,
    elem: Elem,
    block: u32,
}

pub struct Rack {
    columns: Vec<Column>,
    index: HashMap<String, usize>,
    sparse: Vec<u32>,
    generation: Vec<u32>,
    free: Vec<u32>,
    dense: Vec<u32>,
    capacity: usize,
}

impl Rack {
    fn column(&self, name: &str) -> Result<&Column, String> {
        self.index.get(name).map(|at| &self.columns[*at]).ok_or_else(|| format!("rack: there is no column `{name}`"))
    }

    fn row_of(&self, entity: u64) -> Result<usize, String> {
        let slot = (entity & ((1 << SLOT_BITS) - 1)) as usize;
        let generation = (entity >> SLOT_BITS) as u32;
        match (self.generation.get(slot), self.sparse.get(slot)) {
            (Some(found), Some(row)) if *found == generation && *row != NONE => Ok(*row as usize),
            _ => Err(format!("rack: entity {entity} is not alive")),
        }
    }

    fn grow(&mut self, raw: &mut Raw, wanted: usize) -> Result<(), String> {
        if wanted <= self.capacity {
            return Ok(());
        }
        let mut capacity = self.capacity.max(8);
        while capacity < wanted {
            capacity *= 2;
        }
        for column in &self.columns {
            raw.resize(column.block, capacity * column.elem.size())?;
        }
        self.capacity = capacity;
        Ok(())
    }

    fn release(&mut self, raw: &mut Raw) {
        for column in &self.columns {
            raw.release(column.block);
        }
    }
}

fn read(elem: Elem, bytes: &[u8]) -> Value {
    match elem {
        Elem::U8 => Value::Num(f64::from(bytes[0])),
        Elem::I8 => Value::Num(f64::from(bytes[0] as i8)),
        Elem::U16 => Value::Num(f64::from(u16::from_le_bytes([bytes[0], bytes[1]]))),
        Elem::I16 => Value::Num(f64::from(i16::from_le_bytes([bytes[0], bytes[1]]))),
        Elem::U32 => Value::Num(f64::from(u32::from_le_bytes(bytes[..4].try_into().unwrap()))),
        Elem::I32 => Value::Num(f64::from(i32::from_le_bytes(bytes[..4].try_into().unwrap()))),
        Elem::U64 => Value::Num(u64::from_le_bytes(bytes[..8].try_into().unwrap()) as f64),
        Elem::I64 => Value::Num(i64::from_le_bytes(bytes[..8].try_into().unwrap()) as f64),
        Elem::F32 => Value::Num(f64::from(f32::from_le_bytes(bytes[..4].try_into().unwrap()))),
        Elem::F64 => Value::Num(f64::from_le_bytes(bytes[..8].try_into().unwrap())),
        Elem::F32x4 => Value::Vec(Rc::new(Lanes::from_bytes(VKind::F32x4, &bytes[..16]))),
        Elem::I32x4 => Value::Vec(Rc::new(Lanes::from_bytes(VKind::I32x4, &bytes[..16]))),
    }
}

fn write(elem: Elem, bytes: &mut [u8], value: &Value) -> Result<(), String> {
    match (elem, value) {
        (Elem::F32x4 | Elem::I32x4, Value::Vec(lanes)) => {
            let expected = if elem == Elem::F32x4 { VKind::F32x4 } else { VKind::I32x4 };
            if lanes.kind() != expected {
                return Err(format!("rack: this column holds {}, not {}", expected.name(), lanes.kind().name()));
            }
            bytes[..16].copy_from_slice(&lanes.bytes());
            Ok(())
        }
        (Elem::F32x4 | Elem::I32x4, _) => Err("rack: this column needs a vector value".into()),
        (_, Value::Num(n)) => {
            match elem {
                Elem::F32 => bytes[..4].copy_from_slice(&(*n as f32).to_le_bytes()),
                Elem::F64 => bytes[..8].copy_from_slice(&n.to_le_bytes()),
                _ => {
                    if n.fract() != 0.0 || !n.is_finite() {
                        return Err(format!("rack: {n} is not a whole number for an integer column"));
                    }
                    let (low, high): (f64, f64) = match elem {
                        Elem::U8 => (0.0, 255.0),
                        Elem::I8 => (-128.0, 127.0),
                        Elem::U16 => (0.0, 65535.0),
                        Elem::I16 => (-32768.0, 32767.0),
                        Elem::U32 => (0.0, 4294967295.0),
                        Elem::I32 => (-2147483648.0, 2147483647.0),
                        Elem::U64 => (0.0, 9_007_199_254_740_992.0),
                        _ => (-9_007_199_254_740_992.0, 9_007_199_254_740_992.0),
                    };
                    if *n < low || *n > high {
                        return Err(format!("rack: {n} is outside the range of this column"));
                    }
                    let wide = (*n as i64).to_le_bytes();
                    bytes[..elem.size()].copy_from_slice(&wide[..elem.size()]);
                }
            }
            Ok(())
        }
        _ => Err("rack: this column needs a number".into()),
    }
}

fn lanes_f32(bytes: &mut [u8]) -> &mut [f32] {
    unsafe { std::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut f32, bytes.len() / 4) }
}

fn lanes_f64(bytes: &mut [u8]) -> &mut [f64] {
    unsafe { std::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut f64, bytes.len() / 8) }
}

fn lanes_i32(bytes: &mut [u8]) -> &mut [i32] {
    unsafe { std::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut i32, bytes.len() / 4) }
}

#[derive(Clone, Copy)]
enum Op {
    Add,
    Sub,
    Mul,
    Min,
    Max,
}

fn op_of(name: &str) -> Result<Op, String> {
    Ok(match name {
        "add" => Op::Add,
        "sub" => Op::Sub,
        "mul" => Op::Mul,
        "min" => Op::Min,
        "max" => Op::Max,
        other => return Err(format!("rack::combine: the op must be add, sub, mul, min or max, got `{other}`")),
    })
}

fn combine_f32(target: &mut [f32], source: &[f32], op: Op, scale: f32) {
    match op {
        Op::Add => target.iter_mut().zip(source).for_each(|(t, s)| *t += *s * scale),
        Op::Sub => target.iter_mut().zip(source).for_each(|(t, s)| *t -= *s * scale),
        Op::Mul => target.iter_mut().zip(source).for_each(|(t, s)| *t *= *s * scale),
        Op::Min => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.min(*s * scale)),
        Op::Max => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.max(*s * scale)),
    }
}

fn combine_f64(target: &mut [f64], source: &[f64], op: Op, scale: f64) {
    match op {
        Op::Add => target.iter_mut().zip(source).for_each(|(t, s)| *t += *s * scale),
        Op::Sub => target.iter_mut().zip(source).for_each(|(t, s)| *t -= *s * scale),
        Op::Mul => target.iter_mut().zip(source).for_each(|(t, s)| *t *= *s * scale),
        Op::Min => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.min(*s * scale)),
        Op::Max => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.max(*s * scale)),
    }
}

fn combine_i32(target: &mut [i32], source: &[i32], op: Op, scale: i32) {
    match op {
        Op::Add => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.wrapping_add(s.wrapping_mul(scale))),
        Op::Sub => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.wrapping_sub(s.wrapping_mul(scale))),
        Op::Mul => target.iter_mut().zip(source).for_each(|(t, s)| *t = t.wrapping_mul(s.wrapping_mul(scale))),
        Op::Min => target.iter_mut().zip(source).for_each(|(t, s)| *t = (*t).min(s.wrapping_mul(scale))),
        Op::Max => target.iter_mut().zip(source).for_each(|(t, s)| *t = (*t).max(s.wrapping_mul(scale))),
    }
}

fn schema(spec: &str) -> Result<Vec<(String, Elem)>, String> {
    let mut found: Vec<(String, Elem)> = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let (name, kind) = part.split_once(':').ok_or_else(|| format!("rack::table: `{part}` should look like `name:type`"))?;
        let name = name.trim();
        if name.is_empty() || found.iter().any(|(existing, _)| existing == name) {
            return Err(format!("rack::table: the column name `{name}` is empty or repeated"));
        }
        found.push((name.to_string(), Elem::parse(kind.trim())?));
    }
    if found.is_empty() {
        return Err("rack::table: a table needs at least one column".into());
    }
    Ok(found)
}

fn permute(rack: &mut Rack, raw: &mut Raw, order: &[usize]) -> Result<(), String> {
    let count = order.len();
    for column in &rack.columns {
        let width = column.elem.size();
        let region = raw.range(column.block, 0, count * width)?;
        let old = region.to_vec();
        for (to, from) in order.iter().enumerate() {
            region[to * width..(to + 1) * width].copy_from_slice(&old[from * width..(from + 1) * width]);
        }
    }
    let old: Vec<u32> = rack.dense[..count].to_vec();
    for (to, from) in order.iter().enumerate() {
        rack.dense[to] = old[*from];
        rack.sparse[rack.dense[to] as usize] = to as u32;
    }
    Ok(())
}

pub fn call(racks: &mut Slab<Rack>, raw: &mut Raw, item: &str, a: &[Value]) -> R {
    if item == "table" {
        let columns = schema(text(a, 0)?)?;
        let capacity = size(a, 1)?.max(1);
        let mut built = Vec::new();
        let mut index = HashMap::new();
        for (name, elem) in columns {
            let block = raw.create(capacity * elem.size(), 16)?;
            index.insert(name.clone(), built.len());
            built.push(Column { name, elem, block });
        }
        let rack = Rack { columns: built, index, sparse: Vec::new(), generation: Vec::new(), free: Vec::new(), dense: Vec::new(), capacity };
        return Ok(racks.add(HKind::Rack, rack));
    }
    let id = handle(a, 0, HKind::Rack)?;
    if item == "free" {
        let mut rack = racks.take(id, HKind::Rack)?;
        rack.release(raw);
        return Ok(Value::Nil);
    }
    let rack = racks.get(id, HKind::Rack)?;
    Ok(match item {
        "count" => Value::Num(rack.dense.len() as f64),
        "capacity" => Value::Num(rack.capacity as f64),
        "columns" => string(rack.columns.iter().map(|column| column.name.as_str()).collect::<Vec<_>>().join(",")),
        "column" => Value::Handle(HKind::Block, rack.column(text(a, 1)?)?.block),
        "spawn" => {
            let row = rack.dense.len();
            rack.grow(raw, row + 1)?;
            let slot = match rack.free.pop() {
                Some(slot) => slot,
                None => {
                    if rack.sparse.len() >= (1 << SLOT_BITS) {
                        return Err("rack::spawn: a table holds at most 16777216 live entities".into());
                    }
                    rack.sparse.push(NONE);
                    rack.generation.push(0);
                    (rack.sparse.len() - 1) as u32
                }
            };
            rack.sparse[slot as usize] = row as u32;
            rack.dense.push(slot);
            for column in &rack.columns {
                let width = column.elem.size();
                raw.range(column.block, row * width, width)?.fill(0);
            }
            Value::Num(((u64::from(rack.generation[slot as usize]) << SLOT_BITS) | u64::from(slot)) as f64)
        }
        "despawn" => {
            let entity = size(a, 1)? as u64;
            let row = rack.row_of(entity)?;
            let last = rack.dense.len() - 1;
            if row != last {
                for column in &rack.columns {
                    let width = column.elem.size();
                    let region = raw.range(column.block, 0, (last + 1) * width)?;
                    region.copy_within(last * width..(last + 1) * width, row * width);
                }
                let moved = rack.dense[last];
                rack.dense[row] = moved;
                rack.sparse[moved as usize] = row as u32;
            }
            rack.dense.pop();
            let slot = (entity & ((1 << SLOT_BITS) - 1)) as usize;
            rack.sparse[slot] = NONE;
            rack.generation[slot] = rack.generation[slot].wrapping_add(1) & 0x0FFF_FFFF;
            rack.free.push(slot as u32);
            Value::Nil
        }
        "alive" => Value::Bool(rack.row_of(size(a, 1)? as u64).is_ok()),
        "row" => Value::Num(rack.row_of(size(a, 1)? as u64)? as f64),
        "entity" => {
            let row = size(a, 1)?;
            let slot = *rack.dense.get(row).ok_or_else(|| format!("rack::entity: row {row} is outside 0..{}", rack.dense.len()))?;
            Value::Num(((u64::from(rack.generation[slot as usize]) << SLOT_BITS) | u64::from(slot)) as f64)
        }
        "get" | "set" => {
            let column = rack.column(text(a, 1)?)?;
            let row = rack.row_of(size(a, 2)? as u64)?;
            let width = column.elem.size();
            let (elem, block) = (column.elem, column.block);
            let bytes = raw.range(block, row * width, width)?;
            if item == "get" {
                read(elem, bytes)
            } else {
                write(elem, bytes, a.get(3).ok_or("rack::set needs a value")?)?;
                Value::Nil
            }
        }
        "fill" => {
            let column = rack.column(text(a, 1)?)?;
            let (elem, block) = (column.elem, column.block);
            let width = elem.size();
            let mut cell = vec![0u8; width];
            write(elem, &mut cell, a.get(2).ok_or("rack::fill needs a value")?)?;
            let region = raw.range(block, 0, rack.dense.len() * width)?;
            region.chunks_exact_mut(width).for_each(|slot| slot.copy_from_slice(&cell));
            Value::Nil
        }
        "combine" => {
            let target = rack.column(text(a, 1)?)?;
            let source = rack.column(text(a, 2)?)?;
            let (telem, tblock, selem, sblock) = (target.elem, target.block, source.elem, source.block);
            let op = op_of(text(a, 3)?)?;
            let scale = num(a, 4)?;
            if tblock == sblock {
                return Err("rack::combine: the target and the source must be different columns".into());
            }
            if telem != selem {
                return Err("rack::combine: both columns must have the same type".into());
            }
            let count = rack.dense.len();
            let bytes = count * telem.size();
            let (t, s) = raw.pair(tblock, sblock)?;
            let (t, s) = (&mut t[..bytes], &mut s[..bytes]);
            match telem {
                Elem::F32 | Elem::F32x4 => combine_f32(lanes_f32(t), lanes_f32(s), op, scale as f32),
                Elem::F64 => combine_f64(lanes_f64(t), lanes_f64(s), op, scale),
                Elem::I32 | Elem::I32x4 => combine_i32(lanes_i32(t), lanes_i32(s), op, scale as i32),
                other => return Err(format!("rack::combine: {other:?} columns are not supported; use f32, f64, i32 or the vector types")),
            }
            Value::Nil
        }
        "scale" => {
            let column = rack.column(text(a, 1)?)?;
            let (elem, block) = (column.elem, column.block);
            let factor = num(a, 2)?;
            let bytes = rack.dense.len() * elem.size();
            let region = raw.range(block, 0, bytes)?;
            match elem {
                Elem::F32 | Elem::F32x4 => lanes_f32(region).iter_mut().for_each(|v| *v *= factor as f32),
                Elem::F64 => lanes_f64(region).iter_mut().for_each(|v| *v *= factor),
                Elem::I32 | Elem::I32x4 => lanes_i32(region).iter_mut().for_each(|v| *v = v.wrapping_mul(factor as i32)),
                other => return Err(format!("rack::scale: {other:?} columns are not supported")),
            }
            Value::Nil
        }
        "sum" | "min" | "max" => {
            let column = rack.column(text(a, 1)?)?;
            let (elem, block) = (column.elem, column.block);
            let count = rack.dense.len();
            if count == 0 && item != "sum" {
                return Err(format!("rack::{item}: the table is empty"));
            }
            let region = raw.range(block, 0, count * elem.size())?;
            let values: Box<dyn Iterator<Item = f64> + '_> = match elem {
                Elem::F32 => Box::new(lanes_f32(region).iter().map(|v| f64::from(*v))),
                Elem::F64 => Box::new(lanes_f64(region).iter().copied()),
                Elem::I32 => Box::new(lanes_i32(region).iter().map(|v| f64::from(*v))),
                other => return Err(format!("rack::{item}: {other:?} columns are not supported; use f32, f64 or i32")),
            };
            Value::Num(match item {
                "sum" => values.sum(),
                "min" => values.fold(f64::INFINITY, f64::min),
                _ => values.fold(f64::NEG_INFINITY, f64::max),
            })
        }
        "dot" => {
            let first = rack.column(text(a, 1)?)?;
            let second = rack.column(text(a, 2)?)?;
            let (felem, fblock, selem, sblock) = (first.elem, first.block, second.elem, second.block);
            if felem != selem || !matches!(felem, Elem::F32 | Elem::F32x4) {
                return Err("rack::dot: both columns must be f32 or both f32x4".into());
            }
            let bytes = rack.dense.len() * felem.size();
            let (x, y) = raw.pair(fblock, sblock)?;
            let (x, y) = (&mut x[..bytes], &mut y[..bytes]);
            Value::Num(lanes_f32(x).iter().zip(lanes_f32(y).iter()).map(|(p, q)| f64::from(*p) * f64::from(*q)).sum())
        }
        "sort" => {
            let column = rack.column(text(a, 1)?)?;
            let (elem, block) = (column.elem, column.block);
            let descending = matches!(a.get(2), Some(Value::Bool(true)));
            let count = rack.dense.len();
            let region = raw.range(block, 0, count * elem.size())?;
            let keys: Vec<f64> = match elem {
                Elem::F32 => lanes_f32(region).iter().map(|v| f64::from(*v)).collect(),
                Elem::F64 => lanes_f64(region).to_vec(),
                Elem::I32 => lanes_i32(region).iter().map(|v| f64::from(*v)).collect(),
                other => return Err(format!("rack::sort: {other:?} columns cannot be sorted; use f32, f64 or i32")),
            };
            let mut order: Vec<usize> = (0..count).collect();
            order.sort_by(|x, y| {
                let ordering = keys[*x].partial_cmp(&keys[*y]).unwrap_or(std::cmp::Ordering::Equal);
                if descending { ordering.reverse() } else { ordering }
            });
            permute(rack, raw, &order)?;
            Value::Nil
        }
        other => return Err(format!("unknown native function 'rack::{other}'")),
    })
}
