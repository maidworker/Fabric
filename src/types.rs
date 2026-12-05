// custom compiler - trademarked by wudk

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Num,
    Str,
    Bool,
    Nil,
    Any,
}

impl Ty {
    pub fn from_annotation(name: &str) -> Option<Ty> {
        match name {
            "number" => Some(Ty::Num),
            "string" => Some(Ty::Str),
            "bool" => Some(Ty::Bool),
            _ => None,
        }
    }

    pub fn is_known(self) -> bool {
        self != Ty::Any
    }

    pub fn accepts(self, actual: Ty) -> bool {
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
        }
    }

    pub fn from_tag(tag: u8) -> Option<Ty> {
        Some(match tag {
            0 => Ty::Num,
            1 => Ty::Str,
            2 => Ty::Bool,
            3 => Ty::Nil,
            4 => Ty::Any,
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
        })
    }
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
