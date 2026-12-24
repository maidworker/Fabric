use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, IsTerminal, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;

use super::args::{handle, index, int, num, size, string, text};
use super::fs::{Fs, Mode};
use super::brew::Texture;
use super::raw::Raw;
use super::wire::{self, Socket};
use super::strand;
use crate::bytecode::{Function, Name};
use crate::natives::Native;
use crate::types::HKind;
use crate::value::Value;

type R = Result<Value, String>;

pub struct Slab<T>(Vec<Option<T>>);

impl<T> Default for Slab<T> {
    fn default() -> Self {
        Slab(Vec::new())
    }
}

impl<T> Slab<T> {
    pub fn add(&mut self, kind: HKind, item: T) -> Value {
        self.0.push(Some(item));
        Value::Handle(kind, (self.0.len() - 1) as u32)
    }

    pub fn get(&mut self, id: u32, kind: HKind) -> Result<&mut T, String> {
        self.0
            .get_mut(id as usize)
            .and_then(Option::as_mut)
            .ok_or_else(|| format!("the {} has been freed", kind.name()))
    }

    pub fn peek(&self, id: u32, kind: HKind) -> Result<&T, String> {
        self.0
            .get(id as usize)
            .and_then(Option::as_ref)
            .ok_or_else(|| format!("the {} has been freed", kind.name()))
    }

    pub fn take(&mut self, id: u32, kind: HKind) -> Result<T, String> {
        self.0
            .get_mut(id as usize)
            .and_then(Option::take)
            .ok_or_else(|| format!("the {} has been freed", kind.name()))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Nil,
    Bool(bool),
    Num(u64),
    Text(Rc<str>),
}

impl Key {
    fn of(value: &Value) -> Result<Key, String> {
        Ok(match value {
            Value::Nil => Key::Nil,
            Value::Bool(b) => Key::Bool(*b),
            Value::Num(n) => Key::Num(if *n == 0.0 { 0.0f64.to_bits() } else { n.to_bits() }),
            Value::Text(t) => Key::Text(t.clone()),
            other => return Err(format!("a set holds numbers, strings, bools and nil, not {}", other.ty())),
        })
    }

    fn value(&self) -> Value {
        match self {
            Key::Nil => Value::Nil,
            Key::Bool(b) => Value::Bool(*b),
            Key::Num(bits) => Value::Num(f64::from_bits(*bits)),
            Key::Text(t) => Value::Text(t.clone()),
        }
    }

    fn rank(&self) -> (u8, String, f64) {
        match self {
            Key::Nil => (0, String::new(), 0.0),
            Key::Bool(b) => (1, String::new(), f64::from(u8::from(*b))),
            Key::Num(bits) => (2, String::new(), f64::from_bits(*bits)),
            Key::Text(t) => (3, t.to_string(), 0.0),
        }
    }
}

pub enum Stream {
    Read(BufReader<File>),
    Write(BufWriter<File>),
    Both(File),
}

pub struct State {
    pub raw: Raw,
    lists: Slab<Vec<Value>>,
    maps: Slab<BTreeMap<String, Value>>,
    sets: Slab<HashSet<Key>>,
    queues: Slab<VecDeque<Value>>,
    streams: Slab<Stream>,
    rngs: Slab<u64>,
    gens: Slab<super::rand::Gen>,
    trace: super::trace::Trace,
    buffers: Slab<super::atlas::Buffer>,
    racks: Slab<super::rack::Rack>,
    devices: Slab<super::cast::Device>,
    plates: Slab<super::cast::Plate>,
    sounds: Slab<Rc<super::track::Sound>>,
    mixers: Slab<super::track::Mixer>,
    outputs: Slab<super::track::Output>,
    archives: Slab<super::atlas::Archive>,
    pub textures: Slab<Texture>,
    sockets: Vec<Option<Socket>>,
    env: HashMap<String, Option<String>>,
    pub args: Vec<String>,
    pub program: String,
    pub spawned: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            raw: Raw::default(),
            lists: Slab::default(),
            maps: Slab::default(),
            sets: Slab::default(),
            queues: Slab::default(),
            streams: Slab::default(),
            rngs: Slab::default(),
            gens: Slab::default(),
            trace: super::trace::Trace::default(),
            buffers: Slab::default(),
            racks: Slab::default(),
            devices: Slab::default(),
            plates: Slab::default(),
            sounds: Slab::default(),
            mixers: Slab::default(),
            outputs: Slab::default(),
            archives: Slab::default(),
            textures: Slab::default(),
            sockets: Vec::new(),
            env: HashMap::new(),
            args: Vec::new(),
            program: String::new(),
            spawned: false,
        }
    }
}

pub struct Ctx<'a> {
    pub out: &'a mut dyn Write,
    pub functions: &'a HashMap<Name, Rc<Function>>,
    pub base: &'a Path,
    pub fs: &'a mut Fs,
}

pub const EXIT_PREFIX: &str = "\u{0}exit:";

pub fn handles(native: Native) -> bool {
    let name = native.name();
    let Some((namespace, item)) = name.split_once("::") else { return false };
    match namespace {
        "raw" | "host" | "console" | "list" | "map" | "set" | "queue" | "stream" | "wire" | "strand" | "rand" | "trace" | "atlas" | "rack" | "track" | "cast" => true,
        "calc" => item.starts_with("rng"),
        "brew" => item.starts_with("texture"),
        "str" => matches!(item, "split" | "join"),
        "fs" => item == "open_stream",
        "simd" => item.starts_with("load") || item == "store",
        _ => false,
    }
}

impl State {
    pub fn trace_draw(&mut self) {
        self.trace.note_draw();
    }

    pub fn trace_present(&mut self) {
        self.trace.note_present();
    }

    pub fn trace_enter(&mut self, name: &str) {
        self.trace.span_enter(name);
    }

    pub fn trace_leave(&mut self) {
        self.trace.span_leave();
    }

    pub fn trace_report(&self) -> String {
        self.trace.summary()
    }

    pub fn trace_flame(&self) -> String {
        self.trace.folded()
    }

    fn simd(&mut self, item: &str, args: &[Value]) -> Result<Value, String> {
        use crate::simd::Lanes;
        use crate::types::VKind;
        let block = match args.first() {
            Some(Value::Handle(_, id)) => *id,
            _ => return Err(format!("simd::{item} needs a raw::Block")),
        };
        let offset = match args.get(1) {
            Some(Value::Num(n)) if *n >= 0.0 && n.fract() == 0.0 => *n as usize,
            _ => return Err(format!("simd::{item} needs a whole, non-negative byte offset")),
        };
        let region = self.raw.region(block)?;
        let span = |bytes: usize| -> Result<std::ops::Range<usize>, String> {
            match offset.checked_add(bytes) {
                Some(end) if end <= region.len() => Ok(offset..end),
                _ => Err(format!("simd::{item} touches bytes {offset}..{} of a block that is {} bytes", offset.saturating_add(bytes), region.len())),
            }
        };
        match item {
            "load_f32x4" | "load_i32x4" | "load_f32x8" => {
                let kind = match item {
                    "load_f32x4" => VKind::F32x4,
                    "load_i32x4" => VKind::I32x4,
                    _ => VKind::F32x8,
                };
                let range = span(kind.lanes() * 4)?;
                Ok(Value::Vec(std::rc::Rc::new(Lanes::from_bytes(kind, &region[range]))))
            }
            "store" => {
                let Some(Value::Vec(lanes)) = args.get(2) else {
                    return Err("simd::store needs a vector".into());
                };
                let bytes = lanes.bytes();
                let range = span(bytes.len())?;
                region[range].copy_from_slice(&bytes);
                Ok(Value::Nil)
            }
            other => Err(format!("unknown native function 'simd::{other}'")),
        }
    }
}

fn storable(value: &Value) -> Result<Value, String> {
    match value {
        Value::Num(_) | Value::Text(_) | Value::Bool(_) | Value::Nil => Ok(value.clone()),
        other => Err(format!("a {} cannot be stored in a container; containers hold numbers, strings, bools and nil", other.ty())),
    }
}

fn at(len: usize, args: &[Value], position: usize, what: &str) -> Result<usize, String> {
    let found = int(args, position)?;
    usize::try_from(found).ok().filter(|index| *index < len).ok_or_else(|| format!("{what}: index {found} is outside 0..{len}"))
}

fn list_of(items: Vec<Value>, lists: &mut Slab<Vec<Value>>) -> Value {
    lists.add(HKind::List, items)
}

impl State {
    pub fn call(&mut self, native: Native, args: Vec<Value>, ctx: &mut Ctx) -> R {
        let name = native.name();
        let (namespace, item) = name.split_once("::").ok_or_else(|| format!("unknown native function '{name}'"))?;
        let a = args.as_slice();
        match namespace {
            "raw" => self.raw.call(item, a),
            "simd" => self.simd(item, a),
            "host" => self.host(item, a),
            "console" => self.console(item, a, ctx),
            "list" => self.list(item, a),
            "map" => self.map(item, a),
            "set" => self.set(item, a),
            "queue" => self.queue(item, a),
            "stream" => self.stream(item, a),
            "wire" => wire::call(&mut self.sockets, &mut self.raw, item, a),
            "strand" => strand::call(item, a, ctx.functions, ctx.base),
            "calc" => self.rng(item, a),
            "trace" => self.trace.call(item, a),
            "cast" => super::cast::call(&mut self.devices, &mut self.plates, &mut self.raw, item, a),
            "track" => super::track::call(&mut self.sounds, &mut self.mixers, &mut self.outputs, &mut self.raw, item, a),
            "rack" => super::rack::call(&mut self.racks, &mut self.raw, item, a),
            "atlas" => super::atlas::call(&mut self.buffers, &mut self.archives, &mut self.raw, item, a),
            "rand" => super::rand::call(&mut self.gens, &mut self.lists, &mut self.raw, item, a),
            "brew" => self.texture(item, a),
            "str" => self.split_join(item, a),
            "fs" => self.open_stream(a, ctx),
            _ => Err(format!("unknown native function '{name}'")),
        }
    }

    fn host(&mut self, item: &str, a: &[Value]) -> R {
        Ok(match item {
            "arg_count" => index(self.args.len()),
            "arg" => {
                let position = int(a, 0)?;
                usize::try_from(position).ok().and_then(|p| self.args.get(p)).map(string).unwrap_or(Value::Nil)
            }
            "env" => {
                let key = text(a, 0)?;
                match self.env.get(key) {
                    Some(Some(value)) => string(value.clone()),
                    Some(None) => Value::Nil,
                    None => std::env::var(key).map(string).unwrap_or(Value::Nil),
                }
            }
            "env_set" => {
                self.env.insert(text(a, 0)?.to_string(), Some(text(a, 1)?.to_string()));
                Value::Nil
            }
            "env_remove" => {
                self.env.insert(text(a, 0)?.to_string(), None);
                Value::Nil
            }
            "env_names" => {
                let mut names: Vec<String> = std::env::vars().map(|(key, _)| key).collect();
                for (key, value) in &self.env {
                    names.retain(|name| name != key);
                    if value.is_some() {
                        names.push(key.clone());
                    }
                }
                names.sort();
                string(names.join("\n"))
            }
            "exit" => {
                if self.spawned {
                    return Err("host::exit is only allowed on the main thread".into());
                }
                return Err(format!("{EXIT_PREFIX}{}", int(a, 0)?.clamp(i64::from(i32::MIN), i64::from(i32::MAX))));
            }
            "fail" => return Err(text(a, 0)?.to_string()),
            "os" => string(std::env::consts::OS),
            "arch" => string(std::env::consts::ARCH),
            "family" => string(std::env::consts::FAMILY),
            "pointer_width" => Value::Num(f64::from(usize::BITS)),
            "endian" => string(if cfg!(target_endian = "big") { "big" } else { "little" }),
            "cpu_count" => index(std::thread::available_parallelism().map(usize::from).unwrap_or(1)),
            "pid" => Value::Num(f64::from(std::process::id())),
            "cwd" => string(std::env::current_dir().map(|p| p.display().to_string()).map_err(|error| format!("host::cwd: {error}"))?),
            "program" => string(self.program.clone()),
            other => return Err(format!("unknown native function 'host::{other}'")),
        })
    }

    fn console(&mut self, item: &str, a: &[Value], ctx: &mut Ctx) -> R {
        let io = |error: std::io::Error| format!("console::{item}: {error}");
        Ok(match item {
            "read_line" => {
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line).map_err(io)? == 0 {
                    Value::Nil
                } else {
                    string(line.trim_end_matches(['\n', '\r']))
                }
            }
            "read_all" => {
                let mut all = String::new();
                std::io::stdin().read_to_string(&mut all).map_err(io)?;
                string(all)
            }
            "write" => {
                let (body, stream) = (text(a, 0)?, text(a, 1)?);
                match stream {
                    "stdout" => {
                        ctx.out.write_all(body.as_bytes()).map_err(io)?;
                        ctx.out.flush().map_err(io)?;
                    }
                    "stderr" => {
                        std::io::stderr().write_all(body.as_bytes()).map_err(io)?;
                    }
                    other => return Err(format!("console::write: the stream must be `stdout` or `stderr`, got `{other}`")),
                }
                Value::Nil
            }
            "is_terminal" => match text(a, 0)? {
                "stdout" => Value::Bool(std::io::stdout().is_terminal()),
                "stderr" => Value::Bool(std::io::stderr().is_terminal()),
                "stdin" => Value::Bool(std::io::stdin().is_terminal()),
                other => return Err(format!("console::is_terminal: unknown stream `{other}`")),
            },
            other => return Err(format!("unknown native function 'console::{other}'")),
        })
    }

    fn list(&mut self, item: &str, a: &[Value]) -> R {
        if item == "new" {
            return Ok(self.lists.add(HKind::List, Vec::new()));
        }
        let id = handle(a, 0, HKind::List)?;
        if item == "free" {
            self.lists.take(id, HKind::List)?;
            return Ok(Value::Nil);
        }
        if item == "extend" {
            let other = handle(a, 1, HKind::List)?;
            let copy = self.lists.get(other, HKind::List)?.clone();
            self.lists.get(id, HKind::List)?.extend(copy);
            return Ok(Value::Nil);
        }
        let items = self.lists.get(id, HKind::List)?;
        Ok(match item {
            "length" => index(items.len()),
            "push" => {
                items.push(storable(&a[1])?);
                Value::Nil
            }
            "pop" => items.pop().unwrap_or(Value::Nil),
            "get" => items[at(items.len(), a, 1, "list::get")?].clone(),
            "set" => {
                let position = at(items.len(), a, 1, "list::set")?;
                items[position] = storable(&a[2])?;
                Value::Nil
            }
            "insert" => {
                let position = int(a, 1)?;
                let position = usize::try_from(position).ok().filter(|p| *p <= items.len()).ok_or_else(|| format!("list::insert: index {position} is outside 0..={}", items.len()))?;
                items.insert(position, storable(&a[2])?);
                Value::Nil
            }
            "remove" => {
                let position = at(items.len(), a, 1, "list::remove")?;
                items.remove(position)
            }
            "clear" => {
                items.clear();
                Value::Nil
            }
            "contains" => Value::Bool(items.contains(&a[1])),
            "index_of" => Value::Num(items.iter().position(|v| *v == a[1]).map_or(-1.0, |p| p as f64)),
            "reverse" => {
                items.reverse();
                Value::Nil
            }
            "sort" => {
                if items.iter().all(|v| matches!(v, Value::Num(n) if !n.is_nan())) {
                    items.sort_by(|x, y| match (x, y) {
                        (Value::Num(x), Value::Num(y)) => x.total_cmp(y),
                        _ => std::cmp::Ordering::Equal,
                    });
                } else if items.iter().all(|v| matches!(v, Value::Text(_))) {
                    items.sort_by(|x, y| match (x, y) {
                        (Value::Text(x), Value::Text(y)) => x.cmp(y),
                        _ => std::cmp::Ordering::Equal,
                    });
                } else {
                    return Err("list::sort needs a list of only numbers or only strings".into());
                }
                Value::Nil
            }
            "slice" => {
                let (start, end) = (int(a, 1)?.clamp(0, items.len() as i64) as usize, int(a, 2)?.clamp(0, items.len() as i64) as usize);
                let part = if start < end { items[start..end].to_vec() } else { Vec::new() };
                list_of(part, &mut self.lists)
            }
            other => return Err(format!("unknown native function 'list::{other}'")),
        })
    }

    fn map(&mut self, item: &str, a: &[Value]) -> R {
        if item == "new" {
            return Ok(self.maps.add(HKind::Map, BTreeMap::new()));
        }
        let id = handle(a, 0, HKind::Map)?;
        if item == "free" {
            self.maps.take(id, HKind::Map)?;
            return Ok(Value::Nil);
        }
        let entries = self.maps.get(id, HKind::Map)?;
        Ok(match item {
            "length" => index(entries.len()),
            "set" => {
                entries.insert(text(a, 1)?.to_string(), storable(&a[2])?);
                Value::Nil
            }
            "get" => entries.get(text(a, 1)?).cloned().unwrap_or(Value::Nil),
            "has" => Value::Bool(entries.contains_key(text(a, 1)?)),
            "remove" => entries.remove(text(a, 1)?).unwrap_or(Value::Nil),
            "clear" => {
                entries.clear();
                Value::Nil
            }
            "keys" => {
                let keys: Vec<Value> = entries.keys().map(string).collect();
                list_of(keys, &mut self.lists)
            }
            other => return Err(format!("unknown native function 'map::{other}'")),
        })
    }

    fn set(&mut self, item: &str, a: &[Value]) -> R {
        if item == "new" {
            return Ok(self.sets.add(HKind::Set, HashSet::new()));
        }
        let id = handle(a, 0, HKind::Set)?;
        if item == "free" {
            self.sets.take(id, HKind::Set)?;
            return Ok(Value::Nil);
        }
        let members = self.sets.get(id, HKind::Set)?;
        Ok(match item {
            "length" => index(members.len()),
            "add" => Value::Bool(members.insert(Key::of(&a[1])?)),
            "has" => Value::Bool(members.contains(&Key::of(&a[1])?)),
            "remove" => Value::Bool(members.remove(&Key::of(&a[1])?)),
            "clear" => {
                members.clear();
                Value::Nil
            }
            "values" => {
                let mut keys: Vec<&Key> = members.iter().collect();
                keys.sort_by(|x, y| x.rank().partial_cmp(&y.rank()).unwrap_or(std::cmp::Ordering::Equal));
                let values: Vec<Value> = keys.into_iter().map(Key::value).collect();
                list_of(values, &mut self.lists)
            }
            other => return Err(format!("unknown native function 'set::{other}'")),
        })
    }

    fn queue(&mut self, item: &str, a: &[Value]) -> R {
        if item == "new" {
            return Ok(self.queues.add(HKind::Queue, VecDeque::new()));
        }
        let id = handle(a, 0, HKind::Queue)?;
        if item == "free" {
            self.queues.take(id, HKind::Queue)?;
            return Ok(Value::Nil);
        }
        let items = self.queues.get(id, HKind::Queue)?;
        Ok(match item {
            "length" => index(items.len()),
            "push_back" => {
                items.push_back(storable(&a[1])?);
                Value::Nil
            }
            "push_front" => {
                items.push_front(storable(&a[1])?);
                Value::Nil
            }
            "pop_front" => items.pop_front().unwrap_or(Value::Nil),
            "pop_back" => items.pop_back().unwrap_or(Value::Nil),
            "peek_front" => items.front().cloned().unwrap_or(Value::Nil),
            "peek_back" => items.back().cloned().unwrap_or(Value::Nil),
            "clear" => {
                items.clear();
                Value::Nil
            }
            other => return Err(format!("unknown native function 'queue::{other}'")),
        })
    }

    fn split_join(&mut self, item: &str, a: &[Value]) -> R {
        if item == "split" {
            let (body, separator) = (text(a, 0)?, text(a, 1)?);
            if separator.is_empty() {
                return Err("str::split: the separator must not be empty".into());
            }
            let parts: Vec<Value> = body.split(separator).map(string).collect();
            return Ok(list_of(parts, &mut self.lists));
        }
        let items = self.lists.get(handle(a, 0, HKind::List)?, HKind::List)?;
        let parts: Vec<String> = items.iter().map(crate::value::show).collect();
        Ok(string(parts.join(text(a, 1)?)))
    }

    fn texture(&mut self, item: &str, a: &[Value]) -> R {
        if item == "texture" {
            let (width, height, offset) = (size(a, 1)?, size(a, 2)?, size(a, 3)?);
            if width == 0 || height == 0 || width > 16384 || height > 16384 {
                return Err(format!("brew::texture: a texture is 1..16384 pixels on each side, got {width}x{height}"));
            }
            let bytes = width * height * 4;
            let block = handle(a, 0, HKind::Block)?;
            let region = self.raw.region(block)?;
            let end = offset.checked_add(bytes).filter(|end| *end <= region.len()).ok_or_else(|| {
                format!(
                    "brew::texture: {width}x{height} RGBA8 needs {bytes} bytes at offset {offset}, but the block holds {}",
                    region.len()
                )
            })?;
            let pixels = region[offset..end].to_vec();
            return Ok(self.textures.add(HKind::Texture, Texture { width: width as u32, height: height as u32, pixels }));
        }
        let id = handle(a, 0, HKind::Texture)?;
        match item {
            "texture_free" => {
                self.textures.take(id, HKind::Texture)?;
                Ok(Value::Nil)
            }
            "texture_width" => Ok(Value::Num(f64::from(self.textures.get(id, HKind::Texture)?.width))),
            "texture_height" => Ok(Value::Num(f64::from(self.textures.get(id, HKind::Texture)?.height))),
            other => Err(format!("unknown native function 'brew::{other}'")),
        }
    }

    fn rng(&mut self, item: &str, a: &[Value]) -> R {
        if item == "rng" {
            let seed = int(a, 0)? as u64;
            return Ok(self.rngs.add(HKind::Rng, seed ^ 0x9E37_79B9_7F4A_7C15));
        }
        let id = handle(a, 0, HKind::Rng)?;
        if item == "rng_free" {
            self.rngs.take(id, HKind::Rng)?;
            return Ok(Value::Nil);
        }
        let state = self.rngs.get(id, HKind::Rng)?;
        let mut next = || {
            *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = *state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        Ok(match item {
            "rng_float" => Value::Num((next() >> 11) as f64 / (1u64 << 53) as f64),
            "rng_int" => {
                let (low, high) = (int(a, 1)?, int(a, 2)?);
                if low > high {
                    return Err(format!("calc::rng_int: low ({low}) is greater than high ({high})"));
                }
                let span = (high - low) as u64 + 1;
                Value::Num((low + (next() % span) as i64) as f64)
            }
            "rng_bool" => {
                let chance = num(a, 1)?;
                if !(0.0..=1.0).contains(&chance) {
                    return Err("calc::rng_bool: the chance must be between 0 and 1".into());
                }
                Value::Bool(((next() >> 11) as f64 / (1u64 << 53) as f64) < chance)
            }
            other => return Err(format!("unknown native function 'calc::{other}'")),
        })
    }

    fn open_stream(&mut self, a: &[Value], ctx: &mut Ctx) -> R {
        let dir = match a.first() {
            Some(Value::Dir(id)) => *id,
            _ => return Err("fs::open_stream: argument 1 must be an fs::Dir".into()),
        };
        let mode = match text(a, 2)? {
            "read" => Mode::Read,
            "write" => Mode::Write,
            "append" => Mode::Append,
            "readwrite" => Mode::ReadWrite,
            other => return Err(format!("fs::open_stream: the mode must be read, write, append or readwrite, got `{other}`")),
        };
        let file = ctx.fs.open_file(dir, text(a, 1)?, mode)?;
        let stream = match mode {
            Mode::Read => Stream::Read(BufReader::new(file)),
            Mode::Write | Mode::Append => Stream::Write(BufWriter::new(file)),
            Mode::ReadWrite => Stream::Both(file),
        };
        Ok(self.streams.add(HKind::Stream, stream))
    }

    fn stream(&mut self, item: &str, a: &[Value]) -> R {
        let id = handle(a, 0, HKind::Stream)?;
        if item == "close" {
            let mut stream = self.streams.take(id, HKind::Stream)?;
            if let Stream::Write(writer) = &mut stream {
                writer.flush().map_err(|error| format!("stream::close: {error}"))?;
            }
            return Ok(Value::Nil);
        }
        let io = |error: std::io::Error| format!("stream::{item}: {error}");
        let stream = self.streams.get(id, HKind::Stream)?;
        Ok(match item {
            "read_line" => {
                let mut line = String::new();
                let count = match stream {
                    Stream::Read(reader) => reader.read_line(&mut line).map_err(io)?,
                    Stream::Both(file) => {
                        let mut byte = [0u8; 1];
                        let mut bytes = Vec::new();
                        while file.read(&mut byte).map_err(io)? == 1 {
                            bytes.push(byte[0]);
                            if byte[0] == b'\n' {
                                break;
                            }
                        }
                        line = String::from_utf8_lossy(&bytes).into_owned();
                        bytes.len()
                    }
                    Stream::Write(_) => return Err("stream::read_line: the stream is write-only".into()),
                };
                if count == 0 { Value::Nil } else { string(line.trim_end_matches(['\n', '\r'])) }
            }
            "read_text" => {
                let mut buffer = vec![0u8; size(a, 1)?.min(1 << 26)];
                let count = match stream {
                    Stream::Read(reader) => reader.read(&mut buffer),
                    Stream::Both(file) => file.read(&mut buffer),
                    Stream::Write(_) => return Err("stream::read_text: the stream is write-only".into()),
                }
                .map_err(io)?;
                string(String::from_utf8_lossy(&buffer[..count]).into_owned())
            }
            "read_block" => {
                let target = self.raw.range(handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?)?;
                let count = match stream {
                    Stream::Read(reader) => reader.read(target),
                    Stream::Both(file) => file.read(target),
                    Stream::Write(_) => return Err("stream::read_block: the stream is write-only".into()),
                }
                .map_err(io)?;
                index(count)
            }
            "write_text" | "write_block" => {
                let bytes: Vec<u8> = if item == "write_text" {
                    text(a, 1)?.as_bytes().to_vec()
                } else {
                    self.raw.range(handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?)?.to_vec()
                };
                match stream {
                    Stream::Write(writer) => writer.write_all(&bytes),
                    Stream::Both(file) => file.write_all(&bytes),
                    Stream::Read(_) => return Err(format!("stream::{item}: the stream is read-only")),
                }
                .map_err(io)?;
                index(bytes.len())
            }
            "flush" => {
                match stream {
                    Stream::Write(writer) => writer.flush().map_err(io)?,
                    Stream::Both(file) => file.flush().map_err(io)?,
                    Stream::Read(_) => {}
                }
                Value::Nil
            }
            "seek" => {
                let target = match text(a, 2)? {
                    "start" => SeekFrom::Start(size(a, 1)? as u64),
                    "current" => SeekFrom::Current(int(a, 1)?),
                    "end" => SeekFrom::End(-(size(a, 1)? as i64)),
                    other => return Err(format!("stream::seek: `from` must be start, current or end, got `{other}`")),
                };
                let moved = match stream {
                    Stream::Read(reader) => reader.seek(target),
                    Stream::Write(writer) => writer.seek(target),
                    Stream::Both(file) => file.seek(target),
                }
                .map_err(io)?;
                Value::Num(moved as f64)
            }
            "position" => {
                let at = match stream {
                    Stream::Read(reader) => reader.stream_position(),
                    Stream::Write(writer) => writer.stream_position(),
                    Stream::Both(file) => file.stream_position(),
                }
                .map_err(io)?;
                Value::Num(at as f64)
            }
            other => return Err(format!("unknown native function 'stream::{other}'")),
        })
    }
}
