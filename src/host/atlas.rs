use std::sync::OnceLock;

use super::args::{handle, int, size, string, text};
use super::raw::Raw;
use super::state::Slab;
use crate::types::HKind;
use crate::value::Value;

type R = Result<Value, String>;

const MAGIC: &[u8; 4] = b"ATLS";
const VERSION: u32 = 1;
const ALIGN: usize = 16;

#[derive(Default)]
pub struct Buffer {
    bytes: Vec<u8>,
    pos: usize,
}

#[derive(Default)]
pub struct Archive {
    entries: Vec<(String, usize, usize)>,
    data: Vec<u8>,
    source: Option<u32>,
    base: usize,
}

fn table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                value = if value & 1 == 1 { 0xEDB8_8320 ^ (value >> 1) } else { value >> 1 };
            }
            *slot = value;
        }
        table
    })
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let table = table();
    !bytes.iter().fold(!0u32, |crc, byte| table[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8))
}

#[derive(Clone, Copy)]
enum Kind {
    Int { bytes: usize, signed: bool },
    F32,
    F64,
    Varint,
    Zigzag,
}

fn kind_of(name: &str) -> Result<Kind, String> {
    Ok(match name {
        "u8" => Kind::Int { bytes: 1, signed: false },
        "i8" => Kind::Int { bytes: 1, signed: true },
        "u16" => Kind::Int { bytes: 2, signed: false },
        "i16" => Kind::Int { bytes: 2, signed: true },
        "u32" => Kind::Int { bytes: 4, signed: false },
        "i32" => Kind::Int { bytes: 4, signed: true },
        "u64" => Kind::Int { bytes: 8, signed: false },
        "i64" => Kind::Int { bytes: 8, signed: true },
        "f32" => Kind::F32,
        "f64" => Kind::F64,
        "varint" => Kind::Varint,
        "zigzag" => Kind::Zigzag,
        other => return Err(format!("atlas: unknown type `{other}`; use u8 i8 u16 i16 u32 i32 u64 i64 f32 f64 varint zigzag")),
    })
}

fn big(name: &str) -> Result<bool, String> {
    match name {
        "little" => Ok(false),
        "big" => Ok(true),
        other => Err(format!("atlas: endian must be `little` or `big`, got `{other}`")),
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn read_varint(bytes: &[u8], pos: &mut usize) -> Result<u64, String> {
    let (mut value, mut shift) = (0u64, 0u32);
    loop {
        let byte = *bytes.get(*pos).ok_or("atlas: a varint runs past the end of the buffer")?;
        *pos += 1;
        if shift >= 64 || (shift == 63 && byte > 1) {
            return Err("atlas: a varint is too long".into());
        }
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
    }
}

impl Buffer {
    fn write_at(&mut self, data: &[u8]) {
        let end = self.pos + data.len();
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[self.pos..end].copy_from_slice(data);
        self.pos = end;
    }

    fn take(&mut self, count: usize) -> Result<&[u8], String> {
        let end = self.pos.checked_add(count).filter(|end| *end <= self.bytes.len()).ok_or_else(|| {
            format!("atlas: reading {count} byte(s) at {} passes the end ({} bytes)", self.pos, self.bytes.len())
        })?;
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn put(&mut self, kind: Kind, value: &Value, reverse: bool) -> Result<(), String> {
        let Value::Num(number) = value else { return Err("atlas::put: the value must be a number".into()) };
        let mut data: Vec<u8> = match kind {
            Kind::Int { bytes, signed } => {
                let whole = *number;
                if !whole.is_finite() || whole.fract() != 0.0 || whole.abs() > 9_007_199_254_740_992.0 {
                    return Err(format!("atlas::put: {whole} is not a whole number within ±2^53"));
                }
                let whole = whole as i64;
                let bits = (bytes * 8) as u32;
                let (low, high) = if signed { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
                if i128::from(whole) < low || i128::from(whole) > high {
                    return Err(format!("atlas::put: {whole} does not fit in {bits} bits"));
                }
                whole.to_le_bytes()[..bytes].to_vec()
            }
            Kind::F32 => (*number as f32).to_le_bytes().to_vec(),
            Kind::F64 => number.to_le_bytes().to_vec(),
            Kind::Varint => {
                if *number < 0.0 || number.fract() != 0.0 {
                    return Err("atlas::put: a varint must be a non-negative whole number".into());
                }
                let mut out = Vec::new();
                varint(&mut out, *number as u64);
                self.write_at(&out);
                return Ok(());
            }
            Kind::Zigzag => {
                if number.fract() != 0.0 {
                    return Err("atlas::put: a zigzag value must be a whole number".into());
                }
                let whole = *number as i64;
                let mut out = Vec::new();
                varint(&mut out, ((whole << 1) ^ (whole >> 63)) as u64);
                self.write_at(&out);
                return Ok(());
            }
        };
        if reverse {
            data.reverse();
        }
        self.write_at(&data);
        Ok(())
    }

    fn get(&mut self, kind: Kind, reverse: bool) -> R {
        match kind {
            Kind::Varint => Ok(Value::Num(read_varint(&self.bytes.clone(), &mut self.pos)? as f64)),
            Kind::Zigzag => {
                let raw = read_varint(&self.bytes.clone(), &mut self.pos)?;
                Ok(Value::Num((((raw >> 1) as i64) ^ -((raw & 1) as i64)) as f64))
            }
            Kind::Int { bytes, signed } => {
                let mut data = self.take(bytes)?.to_vec();
                if reverse {
                    data.reverse();
                }
                let mut wide = [0u8; 8];
                wide[..bytes].copy_from_slice(&data);
                let mut value = u64::from_le_bytes(wide);
                if signed && bytes < 8 && value >> (bytes * 8 - 1) & 1 == 1 {
                    value |= u64::MAX << (bytes * 8);
                }
                Ok(Value::Num(if signed { value as i64 as f64 } else { value as f64 }))
            }
            Kind::F32 => {
                let mut data = self.take(4)?.to_vec();
                if reverse {
                    data.reverse();
                }
                Ok(Value::Num(f64::from(f32::from_le_bytes([data[0], data[1], data[2], data[3]]))))
            }
            Kind::F64 => {
                let mut data = self.take(8)?.to_vec();
                if reverse {
                    data.reverse();
                }
                let mut wide = [0u8; 8];
                wide.copy_from_slice(&data);
                Ok(Value::Num(f64::from_le_bytes(wide)))
            }
        }
    }

    fn frame_state(&self) -> i64 {
        let Some(header) = self.bytes.get(self.pos..self.pos + 4) else { return -1 };
        let length = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let end = self.pos + 4 + length + 4;
        if end > self.bytes.len() {
            return -1;
        }
        let payload = &self.bytes[self.pos + 4..self.pos + 4 + length];
        let stored = u32::from_le_bytes([self.bytes[end - 4], self.bytes[end - 3], self.bytes[end - 2], self.bytes[end - 1]]);
        if crc32(payload) != stored {
            return -2;
        }
        length as i64
    }
}

fn new_block(raw: &mut Raw, data: &[u8]) -> R {
    let id = raw.create(data.len(), ALIGN)?;
    raw.region(id)?.copy_from_slice(data);
    Ok(Value::Handle(HKind::Block, id))
}

fn serialize(archive: &Archive) -> Vec<u8> {
    let mut toc = Vec::new();
    for (name, offset, length) in &archive.entries {
        toc.extend_from_slice(&(name.len() as u16).to_le_bytes());
        toc.extend_from_slice(name.as_bytes());
        toc.extend_from_slice(&(*offset as u64).to_le_bytes());
        toc.extend_from_slice(&(*length as u64).to_le_bytes());
    }
    let header = 4 + 4 + 4 + 8 + 4;
    let data_start = (header + toc.len()).div_ceil(ALIGN) * ALIGN;
    let mut out = Vec::with_capacity(data_start + archive.data.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(archive.entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data_start as u64).to_le_bytes());
    out.extend_from_slice(&crc32(&archive.data).to_le_bytes());
    out.extend_from_slice(&toc);
    out.resize(data_start, 0);
    out.extend_from_slice(&archive.data);
    out
}

fn parse(bytes: &[u8], source: u32) -> Result<Archive, String> {
    let le32 = |at: usize| -> Result<u32, String> {
        bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "atlas::open: the archive is truncated".to_string())
    };
    if bytes.get(..4) != Some(MAGIC) {
        return Err("atlas::open: this block is not an atlas archive".into());
    }
    if le32(4)? != VERSION {
        return Err(format!("atlas::open: unsupported archive version {}", le32(4)?));
    }
    let count = le32(8)? as usize;
    let data_start = bytes.get(12..20).map(|b| u64::from_le_bytes(b.try_into().unwrap())).ok_or("atlas::open: the archive is truncated")? as usize;
    let mut at = 24;
    let mut entries = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let name_len = bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or("atlas::open: the table of contents is truncated")?;
        at += 2;
        let name = std::str::from_utf8(bytes.get(at..at + name_len).ok_or("atlas::open: the table of contents is truncated")?).map_err(|_| "atlas::open: an entry name is not UTF-8".to_string())?;
        at += name_len;
        let fields = bytes.get(at..at + 16).ok_or("atlas::open: the table of contents is truncated")?;
        let offset = u64::from_le_bytes(fields[..8].try_into().unwrap()) as usize;
        let length = u64::from_le_bytes(fields[8..].try_into().unwrap()) as usize;
        at += 16;
        if data_start.checked_add(offset).and_then(|start| start.checked_add(length)).is_none_or(|end| end > bytes.len()) {
            return Err(format!("atlas::open: entry `{name}` lies outside the archive"));
        }
        entries.push((name.to_string(), offset, length));
    }
    Ok(Archive { entries, data: Vec::new(), source: Some(source), base: data_start })
}

pub fn call(buffers: &mut Slab<Buffer>, archives: &mut Slab<Archive>, raw: &mut Raw, item: &str, a: &[Value]) -> R {
    match item {
        "crc32" => {
            let (block, offset, length) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?);
            return Ok(Value::Num(f64::from(crc32(raw.range(block, offset, length)?))));
        }
        "buffer" => {
            let capacity = size(a, 0)?;
            return Ok(buffers.add(HKind::Buffer, Buffer { bytes: Vec::with_capacity(capacity.min(1 << 28)), pos: 0 }));
        }
        "from_block" => {
            let (block, offset) = (handle(a, 0, HKind::Block)?, size(a, 1)?);
            let length = int(a, 2)?;
            let total = raw.region(block)?.len();
            let length = if length < 0 { total.saturating_sub(offset) } else { length as usize };
            let data = raw.range(block, offset, length)?.to_vec();
            return Ok(buffers.add(HKind::Buffer, Buffer { bytes: data, pos: 0 }));
        }
        "pack" => return Ok(archives.add(HKind::Archive, Archive::default())),
        "open" => {
            let block = handle(a, 0, HKind::Block)?;
            let archive = parse(raw.region(block)?, block)?;
            return Ok(archives.add(HKind::Archive, archive));
        }
        _ => {}
    }
    if matches!(item, "add" | "finish" | "count" | "name" | "length" | "offset" | "find" | "view" | "extract" | "verify" | "archive_free") {
        let id = handle(a, 0, HKind::Archive)?;
        if item == "archive_free" {
            archives.take(id, HKind::Archive)?;
            return Ok(Value::Nil);
        }
        let archive = archives.get(id, HKind::Archive)?;
        let entry = |archive: &Archive, position: usize| -> Result<(String, usize, usize), String> {
            let index = int(a, position)?;
            usize::try_from(index)
                .ok()
                .and_then(|index| archive.entries.get(index).cloned())
                .ok_or_else(|| format!("atlas::{item}: entry {index} does not exist (the archive has {})", archive.entries.len()))
        };
        return match item {
            "add" => {
                if archive.source.is_some() {
                    return Err("atlas::add: an opened archive is read-only".into());
                }
                let name = text(a, 1)?;
                if name.is_empty() || name.len() > 65535 || archive.entries.iter().any(|(existing, _, _)| existing == name) {
                    return Err(format!("atlas::add: `{name}` is empty, too long or already in the archive"));
                }
                let (block, offset, length) = (handle(a, 2, HKind::Block)?, size(a, 3)?, size(a, 4)?);
                let data = raw.range(block, offset, length)?;
                let start = archive.data.len().div_ceil(ALIGN) * ALIGN;
                archive.data.resize(start, 0);
                archive.data.extend_from_slice(data);
                archive.entries.push((name.to_string(), start, length));
                Ok(Value::Num((archive.entries.len() - 1) as f64))
            }
            "finish" => {
                let bytes = serialize(archive);
                new_block(raw, &bytes)
            }
            "count" => Ok(Value::Num(archive.entries.len() as f64)),
            "name" => Ok(string(entry(archive, 1)?.0)),
            "length" => Ok(Value::Num(entry(archive, 1)?.2 as f64)),
            "offset" => Ok(Value::Num((entry(archive, 1)?.1 + archive.base) as f64)),
            "find" => {
                let name = text(a, 1)?;
                Ok(Value::Num(archive.entries.iter().position(|(existing, _, _)| existing == name).map(|index| index as f64).unwrap_or(-1.0)))
            }
            "view" | "extract" => {
                let Some(source) = archive.source else { return Err(format!("atlas::{item}: open a finished archive first")) };
                let (_, offset, length) = entry(archive, 1)?;
                let start = archive.base + offset;
                if item == "view" {
                    Ok(Value::Handle(HKind::Block, raw.slice(source, start, length)?))
                } else {
                    let data = raw.range(source, start, length)?.to_vec();
                    new_block(raw, &data)
                }
            }
            _ => {
                let Some(source) = archive.source else { return Err("atlas::verify: open a finished archive first".into()) };
                let bytes = raw.region(source)?;
                let stored = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
                Ok(Value::Bool(crc32(&bytes[archive.base..]) == stored))
            }
        };
    }
    let id = handle(a, 0, HKind::Buffer)?;
    if item == "free" {
        buffers.take(id, HKind::Buffer)?;
        return Ok(Value::Nil);
    }
    let buffer = buffers.get(id, HKind::Buffer)?;
    Ok(match item {
        "put" => {
            let reverse = big(text(a, 3)?)?;
            buffer.put(kind_of(text(a, 1)?)?, a.get(2).ok_or("atlas::put needs a value")?, reverse)?;
            Value::Nil
        }
        "get" => {
            let reverse = big(text(a, 2)?)?;
            buffer.get(kind_of(text(a, 1)?)?, reverse)?
        }
        "put_text" => {
            let data = text(a, 1)?.as_bytes();
            let mut prefix = Vec::new();
            varint(&mut prefix, data.len() as u64);
            buffer.write_at(&prefix);
            buffer.write_at(data);
            Value::Nil
        }
        "get_text" => {
            let bytes = buffer.bytes.clone();
            let length = read_varint(&bytes, &mut buffer.pos)? as usize;
            let data = buffer.take(length)?;
            string(std::str::from_utf8(data).map_err(|_| "atlas::get_text: the bytes are not UTF-8".to_string())?)
        }
        "put_block" | "append" => {
            let (block, offset, length) = (handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?);
            let data = raw.range(block, offset, length)?;
            if item == "append" {
                buffer.bytes.extend_from_slice(data);
            } else {
                buffer.write_at(data);
            }
            Value::Nil
        }
        "get_block" => {
            let length = size(a, 1)?;
            let data = buffer.take(length)?.to_vec();
            new_block(raw, &data)?
        }
        "align" => {
            let boundary = size(a, 1)?;
            if boundary == 0 || !boundary.is_power_of_two() {
                return Err("atlas::align: the boundary must be a power of two".into());
            }
            let target = buffer.pos.div_ceil(boundary) * boundary;
            let padding = vec![0u8; target - buffer.pos];
            buffer.write_at(&padding);
            Value::Nil
        }
        "seek" => {
            let position = size(a, 1)?;
            if position > buffer.bytes.len() {
                return Err(format!("atlas::seek: position {position} is beyond the end ({} bytes)", buffer.bytes.len()));
            }
            buffer.pos = position;
            Value::Nil
        }
        "tell" => Value::Num(buffer.pos as f64),
        "size" => Value::Num(buffer.bytes.len() as f64),
        "remaining" => Value::Num((buffer.bytes.len() - buffer.pos) as f64),
        "clear" => {
            buffer.bytes.clear();
            buffer.pos = 0;
            Value::Nil
        }
        "compact" => {
            buffer.bytes.drain(..buffer.pos);
            buffer.pos = 0;
            Value::Nil
        }
        "to_block" => new_block(raw, &buffer.bytes.clone())?,
        "frame_begin" => {
            let mark = buffer.pos;
            buffer.write_at(&[0; 4]);
            Value::Num(mark as f64)
        }
        "frame_end" => {
            let mark = size(a, 1)?;
            let start = mark + 4;
            if mark + 4 > buffer.pos {
                return Err("atlas::frame_end: the mark does not belong to an open frame".into());
            }
            let length = (buffer.pos - start) as u32;
            buffer.bytes[mark..mark + 4].copy_from_slice(&length.to_le_bytes());
            let crc = crc32(&buffer.bytes[start..buffer.pos]);
            buffer.write_at(&crc.to_le_bytes());
            Value::Nil
        }
        "frame_ready" => Value::Num(buffer.frame_state() as f64),
        "frame_take" => match buffer.frame_state() {
            -1 => return Err("atlas::frame_take: the frame is not complete yet".into()),
            -2 => return Err("atlas::frame_take: the frame failed its checksum".into()),
            length => {
                let start = buffer.pos + 4;
                let payload = buffer.bytes[start..start + length as usize].to_vec();
                buffer.pos = start + length as usize + 4;
                new_block(raw, &payload)?
            }
        },
        other => return Err(format!("unknown native function 'atlas::{other}'")),
    })
}
