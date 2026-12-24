use std::alloc::{alloc, dealloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::args::{flag, handle, int, num, size, string, text, EXACT};
use crate::types::HKind;
use crate::value::Value;

const LIMIT: usize = 1 << 30;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);

pub fn allocated_bytes() -> u64 {
    TOTAL.load(Ordering::Relaxed) as u64
}

pub fn allocation_count() -> u64 {
    COUNT.load(Ordering::Relaxed) as u64
}

pub fn live_bytes() -> usize {
    LIVE.load(Ordering::Relaxed)
}

pub fn peak_bytes() -> usize {
    PEAK.load(Ordering::Relaxed)
}

pub fn reset_peak() {
    PEAK.store(LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
}

pub struct Mem {
    ptr: *mut u8,
    len: usize,
    layout: Layout,
}

impl Mem {
    fn new(bytes: usize, align: usize, zeroed: bool) -> Result<Mem, String> {
        if bytes > LIMIT {
            return Err(format!("raw: a single allocation is limited to {LIMIT} bytes"));
        }
        if !align.is_power_of_two() || align > 4096 {
            return Err(format!("raw: the alignment {align} must be a power of two no larger than 4096"));
        }
        let layout = Layout::from_size_align(bytes.max(1), align).map_err(|error| format!("raw: {error}"))?;
        let ptr = unsafe { alloc(layout) };
        if ptr.is_null() {
            return Err("raw: the allocation failed".into());
        }
        unsafe { std::ptr::write_bytes(ptr, if zeroed { 0 } else { 0xA5 }, layout.size()) };
        let live = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(live, Ordering::Relaxed);
        TOTAL.fetch_add(layout.size(), Ordering::Relaxed);
        COUNT.fetch_add(1, Ordering::Relaxed);
        Ok(Mem { ptr, len: bytes, layout })
    }
}

impl Drop for Mem {
    fn drop(&mut self) {
        LIVE.fetch_sub(self.layout.size(), Ordering::Relaxed);
        unsafe { dealloc(self.ptr, self.layout) };
    }
}

enum Entry {
    Heap(Mem),
    View { arena: u32, offset: usize, len: usize, epoch: u64 },
    Slice { parent: u32, offset: usize, len: usize },
}

struct Arena {
    mem: Mem,
    cursor: usize,
    epoch: u64,
}

#[derive(Default)]
pub struct Raw {
    blocks: Vec<Option<Entry>>,
    arenas: Vec<Option<Arena>>,
}

#[derive(Clone, Copy)]
enum Width {
    Int { bytes: usize, signed: bool },
    F32,
    F64,
}

fn width_of(name: &str) -> Result<Width, String> {
    Ok(match name {
        "u8" => Width::Int { bytes: 1, signed: false },
        "i8" => Width::Int { bytes: 1, signed: true },
        "u16" => Width::Int { bytes: 2, signed: false },
        "i16" => Width::Int { bytes: 2, signed: true },
        "u32" => Width::Int { bytes: 4, signed: false },
        "i32" => Width::Int { bytes: 4, signed: true },
        "u64" => Width::Int { bytes: 8, signed: false },
        "i64" => Width::Int { bytes: 8, signed: true },
        "f32" => Width::F32,
        "f64" => Width::F64,
        other => return Err(format!("raw: unknown type `{other}`; use u8 i8 u16 i16 u32 i32 u64 i64 f32 f64")),
    })
}

fn big_endian(name: &str) -> Result<bool, String> {
    match name {
        "little" => Ok(false),
        "big" => Ok(true),
        "native" => Ok(cfg!(target_endian = "big")),
        other => Err(format!("raw: endian must be `little`, `big` or `native`, got `{other}`")),
    }
}

fn bit_width(args: &[Value], index: usize) -> Result<u32, String> {
    let width = int(args, index)?;
    if matches!(width, 8 | 16 | 32 | 64) {
        Ok(width as u32)
    } else {
        Err(format!("raw: the width must be 8, 16, 32 or 64, got {width}"))
    }
}

fn mask(width: u32) -> u64 {
    if width == 64 { u64::MAX } else { (1u64 << width) - 1 }
}

fn to_bits(args: &[Value], index: usize, width: u32) -> Result<u64, String> {
    let value = int(args, index)?;
    if value >= 0 {
        if width < 64 && value as u64 > mask(width) {
            return Err(format!("raw: {value} does not fit in {width} bits; use raw::wrap to truncate it"));
        }
        return Ok(value as u64);
    }
    if width < 64 && value < -(1i64 << (width - 1)) {
        return Err(format!("raw: {value} does not fit in {width} bits; use raw::wrap to truncate it"));
    }
    Ok((value as u64) & mask(width))
}

fn from_bits(bits: u64, width: u32, signed: bool) -> Result<Value, String> {
    let bits = bits & mask(width);
    if signed {
        let shift = 64 - width;
        let value = ((bits << shift) as i64) >> shift;
        if value.unsigned_abs() as f64 > EXACT {
            return Err("raw: the result does not fit a Fabric number exactly (limit ±2^53)".into());
        }
        Ok(Value::Num(value as f64))
    } else {
        if bits as f64 > EXACT {
            return Err("raw: the result does not fit a Fabric number exactly (limit 2^53)".into());
        }
        Ok(Value::Num(bits as f64))
    }
}

pub fn bits(item: &str, a: &[Value]) -> Result<Value, String> {
    match item {
        "bit_get" => {
            let (value, bit) = (int(a, 0)?, int(a, 1)?);
            if !(0..64).contains(&bit) {
                return Err("raw::bit_get: the bit index must be between 0 and 63".into());
            }
            Ok(Value::Bool((value >> bit) & 1 == 1))
        }
        "bit_set" => {
            let width = bit_width(a, 3)?;
            let (bit, on) = (int(a, 1)?, flag(a, 2)?);
            if bit < 0 || bit >= i64::from(width) {
                return Err(format!("raw::bit_set: the bit index must be below the width ({width})"));
            }
            let value = to_bits(a, 0, width)?;
            from_bits(if on { value | (1 << bit) } else { value & !(1 << bit) }, width, false)
        }
        "bit_and" | "bit_or" | "bit_xor" => {
            let width = bit_width(a, 2)?;
            let (x, y) = (to_bits(a, 0, width)?, to_bits(a, 1, width)?);
            from_bits(
                match item {
                    "bit_and" => x & y,
                    "bit_or" => x | y,
                    _ => x ^ y,
                },
                width,
                false,
            )
        }
        "bit_not" => {
            let width = bit_width(a, 1)?;
            from_bits(!to_bits(a, 0, width)?, width, false)
        }
        "shift_left" | "shift_right" | "rotate_left" | "rotate_right" => {
            let width = bit_width(a, 2)?;
            let amount = int(a, 1)?;
            if amount < 0 || amount >= i64::from(width) {
                return Err(format!("raw::{item}: the shift must be between 0 and {} for width {width}", width - 1));
            }
            let amount = amount as u32;
            let value = to_bits(a, 0, width)?;
            let m = mask(width);
            match item {
                "shift_left" => from_bits((value << amount) & m, width, false),
                "shift_right" => {
                    if flag(a, 3)? {
                        let shift = 64 - width;
                        let signed = ((value << shift) as i64) >> shift;
                        from_bits((signed >> amount) as u64, width, true)
                    } else {
                        from_bits(value >> amount, width, false)
                    }
                }
                "rotate_left" => from_bits(if amount == 0 { value } else { ((value << amount) | (value >> (width - amount))) & m }, width, false),
                _ => from_bits(if amount == 0 { value } else { ((value >> amount) | (value << (width - amount))) & m }, width, false),
            }
        }
        "popcount" | "leading_zeros" | "trailing_zeros" | "byte_swap" => {
            let width = bit_width(a, 1)?;
            let value = to_bits(a, 0, width)?;
            match item {
                "popcount" => Ok(Value::Num(f64::from(value.count_ones()))),
                "leading_zeros" => Ok(Value::Num(f64::from(value.leading_zeros() - (64 - width)))),
                "trailing_zeros" => Ok(Value::Num(f64::from(value.trailing_zeros().min(width)))),
                _ => from_bits(value.swap_bytes() >> (64 - width), width, false),
            }
        }
        "wrap" => {
            let width = bit_width(a, 1)?;
            let value = int(a, 0)?;
            from_bits((value as u64) & mask(width), width, flag(a, 2)?)
        }
        other => Err(format!("unknown native function 'raw::{other}'")),
    }
}

impl Raw {
    fn entry(&self, id: u32) -> Result<&Entry, String> {
        self.blocks
            .get(id as usize)
            .and_then(Option::as_ref)
            .ok_or_else(|| "raw: the block has been freed".to_string())
    }

    pub fn locate(&self, id: u32) -> Result<(*mut u8, usize), String> {
        self.resolve(id)
    }

    pub fn region(&mut self, id: u32) -> Result<&mut [u8], String> {
        let (ptr, len) = self.resolve(id)?;
        Ok(unsafe { std::slice::from_raw_parts_mut(ptr, len) })
    }

    fn resolve(&self, id: u32) -> Result<(*mut u8, usize), String> {
        match self.entry(id)? {
            Entry::Heap(mem) => Ok((mem.ptr, mem.len)),
            Entry::Slice { parent, offset, len } => {
                let (base, parent_len) = self.resolve(*parent)?;
                match offset.checked_add(*len) {
                    Some(end) if end <= parent_len => Ok((unsafe { base.add(*offset) }, *len)),
                    _ => Err("raw: the block behind this view has shrunk".to_string()),
                }
            }
            Entry::View { arena, offset, len, epoch } => {
                let arena = self
                    .arenas
                    .get(*arena as usize)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| "raw: the arena behind this block has been freed".to_string())?;
                if arena.epoch != *epoch {
                    return Err("raw: the arena was reset after this block was allocated".into());
                }
                Ok((unsafe { arena.mem.ptr.add(*offset) }, *len))
            }
        }
    }

    pub fn range(&mut self, id: u32, offset: usize, length: usize) -> Result<&mut [u8], String> {
        let region = self.region(id)?;
        let end = offset.checked_add(length).filter(|end| *end <= region.len());
        match end {
            Some(end) => Ok(&mut region[offset..end]),
            None => Err(format!("raw: bytes {offset}..{} are outside the block (size {})", offset.saturating_add(length), region.len())),
        }
    }

    pub fn create(&mut self, bytes: usize, align: usize) -> Result<u32, String> {
        let mem = Mem::new(bytes, align, true)?;
        self.blocks.push(Some(Entry::Heap(mem)));
        Ok((self.blocks.len() - 1) as u32)
    }

    pub fn resize(&mut self, id: u32, bytes: usize) -> Result<(), String> {
        let (old, len) = match self.entry(id)? {
            Entry::Heap(mem) => (mem.ptr, mem.len),
            _ => return Err("raw: only heap blocks can be resized".into()),
        };
        let mut grown = Mem::new(bytes, 16, true)?;
        unsafe { std::ptr::copy_nonoverlapping(old, grown.ptr, len.min(bytes)) };
        grown.len = bytes;
        self.blocks[id as usize] = Some(Entry::Heap(grown));
        Ok(())
    }

    pub fn slice(&mut self, parent: u32, offset: usize, len: usize) -> Result<u32, String> {
        let (_, parent_len) = self.resolve(parent)?;
        match offset.checked_add(len) {
            Some(end) if end <= parent_len => {}
            _ => return Err(format!("raw: a view of bytes {offset}..{} does not fit a block of {parent_len} bytes", offset.saturating_add(len))),
        }
        self.blocks.push(Some(Entry::Slice { parent, offset, len }));
        Ok((self.blocks.len() - 1) as u32)
    }

    pub fn release(&mut self, id: u32) {
        if let Some(slot) = self.blocks.get_mut(id as usize) {
            *slot = None;
        }
    }

    pub fn pair(&mut self, first: u32, second: u32) -> Result<(&mut [u8], &mut [u8]), String> {
        let (a, alen) = self.resolve(first)?;
        let (b, blen) = self.resolve(second)?;
        Ok(unsafe { (std::slice::from_raw_parts_mut(a, alen), std::slice::from_raw_parts_mut(b, blen)) })
    }

    fn add(&mut self, entry: Entry) -> Value {
        self.blocks.push(Some(entry));
        Value::Handle(HKind::Block, (self.blocks.len() - 1) as u32)
    }

    pub fn call(&mut self, item: &str, a: &[Value]) -> Result<Value, String> {
        match item {
            "alloc" => {
                let mem = Mem::new(size(a, 0)?, size(a, 1)?, flag(a, 2)?)?;
                Ok(self.add(Entry::Heap(mem)))
            }
            "free" => {
                let id = handle(a, 0, HKind::Block)?;
                match self.entry(id)? {
                    Entry::Heap(_) => {
                        self.blocks[id as usize] = None;
                        Ok(Value::Nil)
                    }
                    Entry::Slice { .. } => {
                        self.blocks[id as usize] = None;
                        Ok(Value::Nil)
                    }
                    Entry::View { .. } => Err("raw::free: arena blocks are released with their arena".into()),
                }
            }
            "slice" => {
                let (parent, offset, length) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?);
                let id = self.slice(parent, offset, length)?;
                Ok(Value::Handle(HKind::Block, id))
            }
            "size" => Ok(Value::Num(self.resolve(handle(a, 0, HKind::Block)?)?.1 as f64)),
            "address" => Ok(Value::Num(self.resolve(handle(a, 0, HKind::Block)?)?.0 as usize as f64)),
            "fill" => {
                let (id, offset, length) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?);
                let byte = int(a, 3)?;
                let byte = u8::try_from(byte).map_err(|_| format!("raw::fill: {byte} is not a byte (0 to 255)"))?;
                self.range(id, offset, length)?.fill(byte);
                Ok(Value::Nil)
            }
            "blend32" => {
                let (id, offset, count) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?);
                let color = int(a, 3)? as u32;
                let alpha = u8::try_from(int(a, 4)?).map_err(|_| "raw::blend32: alpha must be from 0 to 255".to_string())?;
                let length = count.checked_mul(4).ok_or("raw::blend32: the span is too large")?;
                for pixel in self.range(id, offset, length)?.chunks_exact_mut(4) {
                    blend_pixel(pixel, color, alpha);
                }
                Ok(Value::Nil)
            }
            "mask32" => {
                let (id, offset) = (handle(a, 0, HKind::Block)?, size(a, 1)?);
                let (mask, mask_offset, count) = (handle(a, 2, HKind::Block)?, size(a, 3)?, size(a, 4)?);
                let color = int(a, 5)? as u32;
                let length = count.checked_mul(4).ok_or("raw::mask32: the span is too large")?;
                let coverage = self.range(mask, mask_offset, count)?.to_vec();
                for (pixel, alpha) in self.range(id, offset, length)?.chunks_exact_mut(4).zip(coverage) {
                    blend_pixel(pixel, color, alpha);
                }
                Ok(Value::Nil)
            }
            "copy" => {
                let (from, from_offset) = (handle(a, 0, HKind::Block)?, size(a, 1)?);
                let (to, to_offset, length) = (handle(a, 2, HKind::Block)?, size(a, 3)?, size(a, 4)?);
                let source = self.range(from, from_offset, length)?.as_ptr();
                let target = self.range(to, to_offset, length)?;
                unsafe { std::ptr::copy(source, target.as_mut_ptr(), length) };
                Ok(Value::Nil)
            }
            "load" | "store" | "volatile_load" | "volatile_store" => self.typed(item.ends_with("store"), a),
            "atomic_load" | "atomic_store" | "atomic_add" | "atomic_sub" | "atomic_and" | "atomic_or" | "atomic_xor" | "atomic_exchange" | "atomic_cas" => self.atomic(item, a),
            "fence" => {
                let order = atomic_order(text(a, 0)?, "fence")?;
                if order == Ordering::Relaxed {
                    return Err("raw::fence: a relaxed fence does nothing; use acquire, release, acq_rel or seq_cst".into());
                }
                std::sync::atomic::fence(order);
                Ok(Value::Nil)
            }
            "compiler_fence" => {
                std::sync::atomic::compiler_fence(Ordering::SeqCst);
                Ok(Value::Nil)
            }
            "static" => {
                let data = text(a, 0)?.as_bytes();
                let mem = Mem::new(data.len().max(1), 8, true)?;
                let value = self.add(Entry::Heap(mem));
                let id = handle(std::slice::from_ref(&value), 0, HKind::Block)?;
                self.range(id, 0, data.len())?.copy_from_slice(data);
                Ok(value)
            }
            "map" => Err("raw::map views a fixed address and exists only in freestanding builds (`fabric build --freestanding`)".into()),
            "load_text" => {
                let (id, offset, length) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?);
                let bytes = self.range(id, offset, length)?;
                std::str::from_utf8(bytes)
                    .map(string)
                    .map_err(|error| format!("raw::load_text: the bytes are not UTF-8: {error}"))
            }
            "store_text" => {
                let (id, offset) = (handle(a, 0, HKind::Block)?, size(a, 1)?);
                let data = text(a, 2)?.as_bytes();
                self.range(id, offset, data.len())?.copy_from_slice(data);
                Ok(Value::Num(data.len() as f64))
            }
            "arena" => {
                let mem = Mem::new(size(a, 0)?, size(a, 1)?, true)?;
                self.arenas.push(Some(Arena { mem, cursor: 0, epoch: 0 }));
                Ok(Value::Handle(HKind::Arena, (self.arenas.len() - 1) as u32))
            }
            "arena_alloc" => {
                let id = handle(a, 0, HKind::Arena)?;
                let (bytes, align) = (size(a, 1)?, size(a, 2)?);
                if !align.is_power_of_two() {
                    return Err(format!("raw::arena_alloc: the alignment {align} must be a power of two"));
                }
                let arena = self.arena(id)?;
                let base = arena.mem.ptr as usize;
                let start = (base + arena.cursor).next_multiple_of(align) - base;
                let end = start.checked_add(bytes).filter(|end| *end <= arena.mem.len);
                let Some(end) = end else {
                    return Err(format!("raw::arena_alloc: {bytes} bytes do not fit ({} of {} used)", arena.cursor, arena.mem.len));
                };
                arena.cursor = end;
                let epoch = arena.epoch;
                Ok(self.add(Entry::View { arena: id, offset: start, len: bytes, epoch }))
            }
            "arena_used" => Ok(Value::Num(self.arena(handle(a, 0, HKind::Arena)?)?.cursor as f64)),
            "arena_reset" => {
                let arena = self.arena(handle(a, 0, HKind::Arena)?)?;
                arena.cursor = 0;
                arena.epoch += 1;
                unsafe { std::ptr::write_bytes(arena.mem.ptr, 0, arena.mem.len) };
                Ok(Value::Nil)
            }
            "arena_free" => {
                let id = handle(a, 0, HKind::Arena)?;
                self.arena(id)?;
                self.arenas[id as usize] = None;
                Ok(Value::Nil)
            }
            other => bits(other, a),
        }
    }

    fn arena(&mut self, id: u32) -> Result<&mut Arena, String> {
        self.arenas
            .get_mut(id as usize)
            .and_then(Option::as_mut)
            .ok_or_else(|| "raw: the arena has been freed".to_string())
    }

    fn atomic(&mut self, item: &str, a: &[Value]) -> Result<Value, String> {
        use std::sync::atomic::{AtomicU16, AtomicU32, AtomicU64, AtomicU8};
        let operation = &item["atomic_".len()..];
        let id = handle(a, 0, HKind::Block)?;
        let offset = size(a, 1)?;
        let Width::Int { bytes, signed } = width_of(text(a, 2)?)? else {
            return Err(format!("raw::{item}: atomics work on integer types (u8 i8 u16 i16 u32 i32 u64 i64)"));
        };
        let order = atomic_order(text(a, a.len() - 1)?, item)?;
        let region = self.range(id, offset, bytes)?;
        let pointer = region.as_mut_ptr();
        if pointer as usize % bytes != 0 {
            return Err(format!("raw: an atomic access must be aligned to {bytes} bytes; align the block and the offset"));
        }
        let bits = (bytes * 8) as u32;
        let encode = |value: f64| -> Result<u64, String> {
            if !value.is_finite() || value.fract() != 0.0 {
                return Err(format!("raw::{item}: {value} is not a whole number"));
            }
            let (low, high) = if signed { (-(2f64.powi(bits as i32 - 1)), 2f64.powi(bits as i32 - 1) - 1.0) } else { (0.0, 2f64.powi(bits as i32) - 1.0) };
            if value < low || value > high {
                return Err(format!("raw::{item}: {value} does not fit {}", text(a, 2).unwrap_or("")));
            }
            Ok(if signed { (value as i64) as u64 } else { value as u64 })
        };
        let decode = |raw: u64| -> Result<Value, String> {
            let value = if signed {
                let shift = 64 - bits;
                (((raw << shift) as i64) >> shift) as f64
            } else if bytes == 8 {
                raw as f64
            } else {
                (raw & ((1u64 << bits) - 1)) as f64
            };
            if value.abs() > EXACT {
                return Err(format!("raw::{item}: the value does not fit a Fabric number exactly (limit ±2^53)"));
            }
            Ok(Value::Num(value))
        };
        let operand = match operation {
            "load" => 0,
            "cas" => encode(num(a, 3)?)?,
            _ => encode(num(a, 3)?)?,
        };
        let desired = if operation == "cas" { encode(num(a, 4)?)? } else { 0 };
        macro_rules! apply {
            ($atomic:ty, $int:ty) => {{
                let cell = unsafe { <$atomic>::from_ptr(pointer as *mut $int) };
                let operand = operand as $int;
                let load_order = match order {
                    Ordering::Release => Ordering::Relaxed,
                    Ordering::AcqRel => Ordering::Acquire,
                    other => other,
                };
                let store_order = match order {
                    Ordering::Acquire => Ordering::Relaxed,
                    Ordering::AcqRel => Ordering::Release,
                    other => other,
                };
                match operation {
                    "load" => cell.load(load_order) as u64,
                    "store" => {
                        cell.store(operand, store_order);
                        0
                    }
                    "add" => cell.fetch_add(operand, order) as u64,
                    "sub" => cell.fetch_sub(operand, order) as u64,
                    "and" => cell.fetch_and(operand, order) as u64,
                    "or" => cell.fetch_or(operand, order) as u64,
                    "xor" => cell.fetch_xor(operand, order) as u64,
                    "exchange" => cell.swap(operand, order) as u64,
                    _ => match cell.compare_exchange(operand, desired as $int, order, load_order) {
                        Ok(old) | Err(old) => old as u64,
                    },
                }
            }};
        }
        let old = match bytes {
            1 => apply!(AtomicU8, u8),
            2 => apply!(AtomicU16, u16),
            4 => apply!(AtomicU32, u32),
            _ => apply!(AtomicU64, u64),
        };
        if operation == "store" { Ok(Value::Nil) } else { decode(old) }
    }

    fn typed(&mut self, store: bool, a: &[Value]) -> Result<Value, String> {
        let id = handle(a, 0, HKind::Block)?;
        let offset = size(a, 1)?;
        let kind = width_of(text(a, 2)?)?;
        let big = big_endian(text(a, if store { 4 } else { 3 })?)?;
        let length = match kind {
            Width::Int { bytes, .. } => bytes,
            Width::F32 => 4,
            Width::F64 => 8,
        };
        let region = self.range(id, offset, length)?;
        if store {
            let value = num(a, 3)?;
            let mut bytes: Vec<u8> = match kind {
                Width::F32 => (value as f32).to_le_bytes().to_vec(),
                Width::F64 => value.to_le_bytes().to_vec(),
                Width::Int { bytes, signed } => {
                    if !value.is_finite() || value.fract() != 0.0 {
                        return Err(format!("raw::store: {value} is not a whole number"));
                    }
                    let bits = (bytes * 8) as u32;
                    let (low, high) = if signed {
                        (-(2f64.powi(bits as i32 - 1)), 2f64.powi(bits as i32 - 1) - 1.0)
                    } else {
                        (0.0, 2f64.powi(bits as i32) - 1.0)
                    };
                    if value < low || value > high {
                        return Err(format!("raw::store: {value} does not fit {}; use raw::wrap to truncate it first", text(a, 2)?));
                    }
                    let raw = if signed { (value as i64) as u64 } else { value as u64 };
                    raw.to_le_bytes()[..bytes].to_vec()
                }
            };
            if big {
                bytes.reverse();
            }
            region.copy_from_slice(&bytes);
            Ok(Value::Nil)
        } else {
            let mut bytes = region.to_vec();
            if big {
                bytes.reverse();
            }
            bytes.resize(8, 0);
            let mut raw = [0u8; 8];
            raw.copy_from_slice(&bytes);
            let wide = u64::from_le_bytes(raw);
            match kind {
                Width::F32 => Ok(Value::Num(f64::from(f32::from_bits(wide as u32)))),
                Width::F64 => Ok(Value::Num(f64::from_bits(wide))),
                Width::Int { bytes, signed } => {
                    let width = (bytes * 8) as u32;
                    if signed {
                        let shift = 64 - width;
                        let value = ((wide << shift) as i64) >> shift;
                        if value.unsigned_abs() as f64 > EXACT {
                            return Err("raw::load: the value does not fit a Fabric number exactly (limit ±2^53)".into());
                        }
                        Ok(Value::Num(value as f64))
                    } else {
                        if wide as f64 > EXACT {
                            return Err("raw::load: the value does not fit a Fabric number exactly (limit 2^53)".into());
                        }
                        Ok(Value::Num(wide as f64))
                    }
                }
            }
        }
    }
}

fn atomic_order(name: &str, item: &str) -> Result<Ordering, String> {
    Ok(match name {
        "relaxed" => Ordering::Relaxed,
        "acquire" => Ordering::Acquire,
        "release" => Ordering::Release,
        "acq_rel" => Ordering::AcqRel,
        "seq_cst" => Ordering::SeqCst,
        other => return Err(format!("raw::{item}: `->order` must be relaxed, acquire, release, acq_rel or seq_cst, not `{other}`")),
    })
}

fn blend_pixel(pixel: &mut [u8], color: u32, alpha: u8) {
    if alpha == 0 {
        return;
    }
    let weight = u32::from(alpha);
    for (channel, under) in pixel.iter_mut().take(3).enumerate() {
        let over = (color >> (channel * 8)) & 255;
        let sum = over * weight + u32::from(*under) * (255 - weight) + 128;
        *under = ((sum + (sum >> 8)) >> 8) as u8;
    }
    pixel[3] = 255;
}
