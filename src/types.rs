// custom compiler - trademarked by wudk

use std::fmt;
use std::sync::Mutex;

static USER_TYPES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn user_type(name: &str) -> Ty {
    let mut names = USER_TYPES.lock().unwrap();
    let index = match names.iter().position(|known| known == name) {
        Some(index) => index,
        None => {
            names.push(name.to_string());
            names.len() - 1
        }
    };
    Ty::User(index as u32)
}

pub fn user_type_name(id: u32) -> String {
    USER_TYPES.lock().unwrap().get(id as usize).cloned().unwrap_or_else(|| "?".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scalar {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
}

impl Scalar {
    pub const ALL: [Scalar; 10] = [Scalar::I8, Scalar::I16, Scalar::I32, Scalar::I64, Scalar::U8, Scalar::U16, Scalar::U32, Scalar::U64, Scalar::F32, Scalar::F64];

    pub fn name(self) -> &'static str {
        match self {
            Scalar::I8 => "i8",
            Scalar::I16 => "i16",
            Scalar::I32 => "i32",
            Scalar::I64 => "i64",
            Scalar::U8 => "u8",
            Scalar::U16 => "u16",
            Scalar::U32 => "u32",
            Scalar::U64 => "u64",
            Scalar::F32 => "f32",
            Scalar::F64 => "f64",
        }
    }

    pub fn from_name(name: &str) -> Option<Scalar> {
        Scalar::ALL.iter().copied().find(|scalar| scalar.name() == name)
    }

    pub fn size(self) -> usize {
        match self {
            Scalar::I8 | Scalar::U8 => 1,
            Scalar::I16 | Scalar::U16 => 2,
            Scalar::I32 | Scalar::U32 | Scalar::F32 => 4,
            Scalar::I64 | Scalar::U64 | Scalar::F64 => 8,
        }
    }

    pub fn tag(self) -> u8 {
        Scalar::ALL.iter().position(|scalar| *scalar == self).unwrap_or(0) as u8
    }

    pub fn from_tag(tag: u8) -> Option<Scalar> {
        Scalar::ALL.get(tag as usize).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HKind {
    Block,
    Arena,
    Thread,
    Mutex,
    Atomic,
    Chan,
    List,
    Map,
    Set,
    Queue,
    Stream,
    Rng,
    Socket,
    Texture,
    Gen,
    Buffer,
    Archive,
    Rack,
    Mixer,
    Sound,
    Device,
    Plate,
    Output,
}

impl HKind {
    pub const ALL: [HKind; 23] = [
        HKind::Block,
        HKind::Arena,
        HKind::Thread,
        HKind::Mutex,
        HKind::Atomic,
        HKind::Chan,
        HKind::List,
        HKind::Map,
        HKind::Set,
        HKind::Queue,
        HKind::Stream,
        HKind::Rng,
        HKind::Socket,
        HKind::Texture,
        HKind::Gen,
        HKind::Buffer,
        HKind::Archive,
        HKind::Rack,
        HKind::Mixer,
        HKind::Sound,
        HKind::Device,
        HKind::Plate,
        HKind::Output,
    ];

    pub fn name(self) -> &'static str {
        match self {
            HKind::Block => "raw::Block",
            HKind::Arena => "raw::Arena",
            HKind::Thread => "strand::Thread",
            HKind::Mutex => "strand::Mutex",
            HKind::Atomic => "strand::Atomic",
            HKind::Chan => "strand::Channel",
            HKind::List => "list::List",
            HKind::Map => "map::Map",
            HKind::Set => "set::Set",
            HKind::Queue => "queue::Queue",
            HKind::Stream => "fs::Stream",
            HKind::Rng => "calc::Rng",
            HKind::Socket => "wire::Socket",
            HKind::Texture => "brew::Texture",
            HKind::Gen => "rand::Gen",
            HKind::Buffer => "atlas::Buffer",
            HKind::Archive => "atlas::Archive",
            HKind::Rack => "rack::Rack",
            HKind::Mixer => "track::Mixer",
            HKind::Sound => "track::Sound",
            HKind::Device => "cast::Device",
            HKind::Plate => "cast::Buffer",
            HKind::Output => "track::Output",
        }
    }

    pub fn index(self) -> u8 {
        HKind::ALL.iter().position(|kind| *kind == self).unwrap_or(0) as u8
    }

    pub fn from_index(index: u8) -> Option<HKind> {
        HKind::ALL.get(index as usize).copied()
    }

    pub fn is_capability(self) -> bool {
        !matches!(self, HKind::Mutex | HKind::Atomic | HKind::Chan)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Num,
    Str,
    Bool,
    Nil,
    Any,
    Sink,
    Window,
    Frame,
    Lib,
    Dir,
    Handle(HKind),
    Vec(VKind),
    User(u32),
    Func,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VKind {
    F32x4,
    I32x4,
    F32x8,
}

impl VKind {
    pub const ALL: [VKind; 3] = [VKind::F32x4, VKind::I32x4, VKind::F32x8];

    pub fn name(self) -> &'static str {
        match self {
            VKind::F32x4 => "f32x4",
            VKind::I32x4 => "i32x4",
            VKind::F32x8 => "f32x8",
        }
    }

    pub fn lanes(self) -> usize {
        match self {
            VKind::F32x4 | VKind::I32x4 => 4,
            VKind::F32x8 => 8,
        }
    }

    pub fn is_float(self) -> bool {
        self != VKind::I32x4
    }
}

impl Ty {
    pub fn from_annotation(name: &str) -> Option<Ty> {
        match name {
            "number" => Some(Ty::Num),
            "string" => Some(Ty::Str),
            "bool" => Some(Ty::Bool),
            "io::Stdout" | "io::Sink" | "Sink" => Some(Ty::Sink),
            "ink::Window" => Some(Ty::Window),
            "brew::Frame" => Some(Ty::Frame),
            "bridge::Lib" => Some(Ty::Lib),
            "fs::Dir" => Some(Ty::Dir),
            "fn" => Some(Ty::Func),
            "any" => Some(Ty::Any),
            other if VKind::ALL.iter().any(|kind| kind.name() == other) => VKind::ALL.iter().find(|kind| kind.name() == other).map(|kind| Ty::Vec(*kind)),
            other => match HKind::ALL.iter().find(|kind| kind.name() == other) {
                Some(kind) => Some(Ty::Handle(*kind)),
                None if is_type_path(other) => Some(user_type(other)),
                None => None,
            },
        }
    }

    pub fn is_known(self) -> bool {
        self != Ty::Any
    }

    pub fn is_capability(self) -> bool {
        matches!(self, Ty::Sink | Ty::Window | Ty::Frame | Ty::Lib | Ty::Dir) || matches!(self, Ty::Handle(kind) if kind.is_capability())
    }

    pub fn is_emit_target(self) -> bool {
        matches!(self, Ty::Sink | Ty::Frame)
    }

    pub fn accepts(self, actual: Ty) -> bool {
        if self.is_capability() { return actual == self; }
        self == Ty::Any || actual == Ty::Any || self == actual
    }

    pub fn join(self, other: Ty) -> Ty {
        if self == other { self } else { Ty::Any }
    }

    pub fn tag(self) -> u8 {
        match self {
            Ty::Num => 0,
            Ty::Str => 1,
            Ty::Bool => 2,
            Ty::Nil => 3,
            Ty::Any => 4,
            Ty::Sink => 5,
            Ty::Window => 6,
            Ty::Frame => 7,
            Ty::Lib => 8,
            Ty::Dir => 9,
            Ty::Handle(kind) => 10 + kind.index(),
            Ty::Vec(VKind::F32x4) => 100,
            Ty::Vec(VKind::I32x4) => 101,
            Ty::Vec(VKind::F32x8) => 102,
            Ty::User(_) => 103,
            Ty::Func => 104,
        }
    }

    pub fn from_tag(tag: u8) -> Option<Ty> {
        Some(match tag {
            0 => Ty::Num,
            1 => Ty::Str,
            2 => Ty::Bool,
            3 => Ty::Nil,
            4 => Ty::Any,
            5 => Ty::Sink,
            6 => Ty::Window,
            7 => Ty::Frame,
            8 => Ty::Lib,
            9 => Ty::Dir,
            100 => Ty::Vec(VKind::F32x4),
            101 => Ty::Vec(VKind::I32x4),
            102 => Ty::Vec(VKind::F32x8),
            104 => Ty::Func,
            10..=99 => return HKind::from_index(tag - 10).map(Ty::Handle),
            _ => return None,
        })
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Ty::Num => "number",
            Ty::Str => "string",
            Ty::Bool => "bool",
            Ty::Nil => "nil",
            Ty::Any => "any",
            Ty::Sink => "io::Sink",
            Ty::Window => "ink::Window",
            Ty::Frame => "brew::Frame",
            Ty::Lib => "bridge::Lib",
            Ty::Dir => "fs::Dir",
            Ty::Handle(kind) => kind.name(),
            Ty::Vec(kind) => kind.name(),
            Ty::User(id) => return f.write_str(&user_type_name(*id)),
            Ty::Func => "fn",
        })
    }
}

fn is_type_path(text: &str) -> bool {
    !text.is_empty()
        && text.split("::").all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(|first| first.is_alphabetic() || first == '_') && chars.all(|c| c.is_alphanumeric() || c == '_')
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Coalesce,
    And,
    Or,
}

impl BinOp {
    pub const ALL: [BinOp; 16] = [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::FloorDiv,
        BinOp::Mod,
        BinOp::Pow,
        BinOp::Eq,
        BinOp::Ne,
        BinOp::Lt,
        BinOp::Gt,
        BinOp::Le,
        BinOp::Ge,
        BinOp::Coalesce,
        BinOp::And,
        BinOp::Or,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::FloorDiv => "//",
            BinOp::Mod => "%",
            BinOp::Pow => "**",
            BinOp::Eq => "==",
            BinOp::Ne => "!~",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::Le => "<=",
            BinOp::Ge => ">=",
            BinOp::Coalesce => "??",
            BinOp::And => "and",
            BinOp::Or => "or",
        }
    }

    pub fn from_symbol(symbol: &str) -> Option<BinOp> {
        Some(match symbol {
            "+" => BinOp::Add,
            "-" => BinOp::Sub,
            "*" => BinOp::Mul,
            "/" => BinOp::Div,
            "//" => BinOp::FloorDiv,
            "%" => BinOp::Mod,
            "**" => BinOp::Pow,
            "==" | "~" => BinOp::Eq,
            "!~" => BinOp::Ne,
            "<" => BinOp::Lt,
            ">" => BinOp::Gt,
            "<=" => BinOp::Le,
            ">=" => BinOp::Ge,
            "??" => BinOp::Coalesce,
            "and" => BinOp::And,
            "or" => BinOp::Or,
            _ => return None,
        })
    }

    pub fn tag(self) -> u8 {
        BinOp::ALL.iter().position(|op| *op == self).unwrap() as u8
    }

    pub fn from_tag(tag: u8) -> Option<BinOp> {
        BinOp::ALL.get(tag as usize).copied()
    }

    pub fn is_arithmetic(self) -> bool {
        matches!(
            self,
            BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod | BinOp::Pow
        )
    }

    pub fn is_division(self) -> bool {
        matches!(self, BinOp::Div | BinOp::FloorDiv | BinOp::Mod)
    }

    pub fn is_ordering(self) -> bool {
        matches!(self, BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge)
    }

    pub fn is_equality(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne)
    }

    pub fn is_logical(self) -> bool {
        matches!(self, BinOp::And | BinOp::Or)
    }
}

impl fmt::Display for BinOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Local,
    Global,
}

impl Scope {
    pub fn tag(self) -> u8 {
        match self {
            Scope::Local => 0,
            Scope::Global => 1,
        }
    }

    pub fn from_tag(tag: u8) -> Option<Scope> {
        match tag {
            0 => Some(Scope::Local),
            1 => Some(Scope::Global),
            _ => None,
        }
    }
}
