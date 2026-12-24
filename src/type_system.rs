// custom compiler - trademarked by wudk
// Shared type, ABI-layout, trait-resolution, and borrow-analysis primitives.
// This module is deliberately independent from the parser/VM until the new
// language syntax and lowering are wired into both execution backends.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntWidth {
    I8,
    I16,
    I32,
    I64,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
    Isize,
    Usize,
}

impl IntWidth {
    pub fn bits(self, pointer_bits: u8) -> u16 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::I64 | Self::U64 => 64,
            Self::I128 | Self::U128 => 128,
            Self::Isize | Self::Usize => pointer_bits as u16,
        }
    }

    pub fn is_signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32 | Self::I64 | Self::I128 | Self::Isize)
    }

    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "i8" => Self::I8, "i16" => Self::I16, "i32" => Self::I32,
            "i64" => Self::I64, "i128" => Self::I128,
            "u8" => Self::U8, "u16" => Self::U16, "u32" => Self::U32,
            "u64" => Self::U64, "u128" => Self::U128,
            "isize" => Self::Isize, "usize" => Self::Usize,
            _ => return None,
        })
    }
}

impl fmt::Display for IntWidth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::I8 => "i8", Self::I16 => "i16", Self::I32 => "i32",
            Self::I64 => "i64", Self::I128 => "i128", Self::U8 => "u8",
            Self::U16 => "u16", Self::U32 => "u32", Self::U64 => "u64",
            Self::U128 => "u128", Self::Isize => "isize", Self::Usize => "usize",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FloatWidth { F32, F64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mutability { Shared, Mutable }

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Type {
    Unit,
    Bool,
    Char,
    Int(IntWidth),
    Float(FloatWidth),
    String,
    Bytes,
    Named(String, Vec<Type>),
    Tuple(Vec<Type>),
    Array(Box<Type>, usize),
    Slice(Box<Type>),
    Reference { mutability: Mutability, target: Box<Type> },
    RawPointer { mutability: Mutability, target: Box<Type> },
    Function { params: Vec<Type>, result: Box<Type> },
    SelfType,
}

impl Type {
    pub fn reference(target: Type) -> Self {
        Self::Reference { mutability: Mutability::Shared, target: Box::new(target) }
    }

    pub fn mutable_reference(target: Type) -> Self {
        Self::Reference { mutability: Mutability::Mutable, target: Box::new(target) }
    }

    pub fn raw_pointer(target: Type) -> Self {
        Self::RawPointer { mutability: Mutability::Mutable, target: Box::new(target) }
    }

    pub fn byte_slice() -> Self { Self::Slice(Box::new(Self::Int(IntWidth::U8))) }

    pub fn is_integer(&self) -> bool { matches!(self, Self::Int(_)) }

    pub fn is_numeric(&self) -> bool { matches!(self, Self::Int(_) | Self::Float(_)) }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit => f.write_str("unit"),
            Self::Bool => f.write_str("bool"),
            Self::Char => f.write_str("char"),
            Self::Int(width) => write!(f, "{width}"),
            Self::Float(FloatWidth::F32) => f.write_str("f32"),
            Self::Float(FloatWidth::F64) => f.write_str("f64"),
            Self::String => f.write_str("string"),
            Self::Bytes => f.write_str("bytes"),
            Self::Named(name, args) if args.is_empty() => f.write_str(name),
            Self::Named(name, args) => write!(f, "{name}<{}>", args.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
            Self::Tuple(items) => write!(f, "({})", items.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
            Self::Array(item, count) => write!(f, "[{item}; {count}]"),
            Self::Slice(item) => write!(f, "[{item}]"),
            Self::Reference { mutability: Mutability::Shared, target } => write!(f, "&{target}"),
            Self::Reference { mutability: Mutability::Mutable, target } => write!(f, "&mut {target}"),
            Self::RawPointer { mutability: Mutability::Shared, target } => write!(f, "*const {target}"),
            Self::RawPointer { mutability: Mutability::Mutable, target } => write!(f, "*mut {target}"),
            Self::Function { params, result } => write!(f, "fn({}) -> {result}", params.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
            Self::SelfType => f.write_str("Self"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetLayout {
    pub pointer_bytes: u8,
    pub pointer_alignment: u8,
}

impl TargetLayout {
    pub const fn new(pointer_bytes: u8) -> Self {
        Self { pointer_bytes, pointer_alignment: pointer_bytes }
    }

    pub const HOST: Self = Self::new(std::mem::size_of::<usize>() as u8);

    fn pointer_bits(self) -> u8 { self.pointer_bytes * 8 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: usize,
    pub alignment: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub ty: Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<Field>,
    pub repr_c: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TypeEnvironment {
    structs: BTreeMap<String, StructDef>,
}

impl TypeEnvironment {
    pub fn define_struct(&mut self, definition: StructDef) -> Result<(), String> {
        if self.structs.contains_key(&definition.name) {
            return Err(format!("type `{}` is already defined", definition.name));
        }
        let mut names = BTreeSet::new();
        for field in &definition.fields {
            if !names.insert(field.name.clone()) {
                return Err(format!("field `{}` is duplicated in `{}`", field.name, definition.name));
            }
        }
        self.structs.insert(definition.name.clone(), definition);
        Ok(())
    }

    pub fn structure(&self, name: &str) -> Option<&StructDef> { self.structs.get(name) }

    pub fn layout(&self, ty: &Type, target: TargetLayout) -> Result<Layout, String> {
        let pointer = target.pointer_bytes as usize;
        let pointer_layout = Layout { size: pointer, alignment: target.pointer_alignment as usize };
        let scalar = |size: usize| Layout { size, alignment: size.min(16).max(1) };
        match ty {
            Type::Unit => Ok(Layout { size: 0, alignment: 1 }),
            Type::Bool => Ok(scalar(1)),
            Type::Char | Type::Int(IntWidth::I8 | IntWidth::U8) => Ok(scalar(1)),
            Type::Int(IntWidth::I16 | IntWidth::U16) => Ok(scalar(2)),
            Type::Int(IntWidth::I32 | IntWidth::U32) | Type::Float(FloatWidth::F32) => Ok(scalar(4)),
            Type::Int(IntWidth::I64 | IntWidth::U64) | Type::Float(FloatWidth::F64) => Ok(scalar(8)),
            Type::Int(IntWidth::I128 | IntWidth::U128) => Ok(scalar(16)),
            Type::Int(IntWidth::Isize | IntWidth::Usize) => Ok(pointer_layout),
            Type::String | Type::Bytes | Type::Function { .. } => Ok(pointer_layout),
            Type::Reference { target: inner, .. } | Type::RawPointer { target: inner, .. }
                if matches!(inner.as_ref(), Type::Slice(_)) => Ok(Layout { size: pointer * 2, alignment: target.pointer_alignment as usize }),
            Type::Reference { .. } | Type::RawPointer { .. } => Ok(pointer_layout),
            Type::Slice(_) => Err("a slice is unsized; store it behind a reference or pointer".into()),
            Type::Array(element, count) => {
                let item = self.layout(element, target)?;
                let stride = align_up(item.size, item.alignment)?;
                Ok(Layout { size: stride.checked_mul(*count).ok_or("array layout overflows target address space")?, alignment: item.alignment })
            }
            Type::Tuple(items) => self.layout_fields(items.iter().enumerate().map(|(i, ty)| (i.to_string(), ty)), target),
            Type::Named(name, args) if args.is_empty() => {
                let definition = self.structs.get(name).ok_or_else(|| format!("unknown type `{name}`"))?;
                self.layout_fields(definition.fields.iter().map(|field| (field.name.clone(), &field.ty)), target)
            }
            Type::Named(name, _) => Err(format!("generic layout for `{name}` requires monomorphization")),
            Type::SelfType => Err("`Self` has no layout outside a trait implementation".into()),
        }
    }

    fn layout_fields<'a>(&self, fields: impl Iterator<Item = (String, &'a Type)>, target: TargetLayout) -> Result<Layout, String> {
        let mut size = 0usize;
        let mut alignment = 1usize;
        for (_, ty) in fields {
            let field = self.layout(ty, target)?;
            size = align_up(size, field.alignment)?;
            size = size.checked_add(field.size).ok_or("struct layout overflows target address space")?;
            alignment = alignment.max(field.alignment);
        }
        Ok(Layout { size: align_up(size, alignment)?, alignment })
    }
}

fn align_up(value: usize, alignment: usize) -> Result<usize, String> {
    if alignment == 0 || !alignment.is_power_of_two() { return Err("invalid type alignment".into()); }
    value.checked_add(alignment - 1).map(|n| n & !(alignment - 1)).ok_or_else(|| "type layout overflows target address space".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver { Value, Shared, Mutable }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodSig {
    pub receiver: Receiver,
    pub params: Vec<Type>,
    pub result: Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraitDef {
    pub name: String,
    pub methods: BTreeMap<String, MethodSig>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraitImpl {
    pub trait_name: String,
    pub for_type: Type,
    pub methods: BTreeMap<String, MethodSig>,
}

#[derive(Clone, Debug, Default)]
pub struct TraitRegistry {
    traits: BTreeMap<String, TraitDef>,
    implementations: BTreeMap<(String, Type), TraitImpl>,
}

impl TraitRegistry {
    pub fn define_trait(&mut self, definition: TraitDef) -> Result<(), String> {
        if self.traits.contains_key(&definition.name) {
            return Err(format!("trait `{}` is already defined", definition.name));
        }
        self.traits.insert(definition.name.clone(), definition);
        Ok(())
    }

    pub fn implement(&mut self, implementation: TraitImpl) -> Result<(), String> {
        let trait_def = self.traits.get(&implementation.trait_name)
            .ok_or_else(|| format!("unknown trait `{}`", implementation.trait_name))?;
        let key = (implementation.trait_name.clone(), implementation.for_type.clone());
        if self.implementations.contains_key(&key) {
            return Err(format!("conflicting implementation of `{}` for `{}`", key.0, key.1));
        }
        for (name, required) in &trait_def.methods {
            let supplied = implementation.methods.get(name)
                .ok_or_else(|| format!("implementation of `{}` for `{}` is missing method `{name}`", key.0, key.1))?;
            if supplied != required {
                return Err(format!("method `{name}` has the wrong signature in implementation of `{}` for `{}`", key.0, key.1));
            }
        }
        if let Some(extra) = implementation.methods.keys().find(|name| !trait_def.methods.contains_key(*name)) {
            return Err(format!("method `{extra}` is not a member of trait `{}`", key.0));
        }
        self.implementations.insert(key, implementation);
        Ok(())
    }

    pub fn resolve(&self, trait_name: &str, for_type: &Type) -> Option<&TraitImpl> {
        self.implementations.get(&(trait_name.to_string(), for_type.clone()))
    }

    pub fn trait_def(&self, name: &str) -> Option<&TraitDef> { self.traits.get(name) }
}

pub fn writer_trait() -> TraitDef {
    let result = Type::Named("Result".into(), vec![Type::Int(IntWidth::Usize), Type::Named("IoError".into(), vec![])]);
    TraitDef {
        name: "Writer".into(),
        methods: BTreeMap::from([("write".into(), MethodSig {
            receiver: Receiver::Mutable,
            params: vec![Type::reference(Type::Slice(Box::new(Type::Int(IntWidth::U8))))],
            result,
        })]),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanKind { Shared, Mutable }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loan {
    pub place: String,
    pub reference: String,
    pub kind: LoanKind,
    pub region: u32,
}

#[derive(Clone, Debug, Default)]
pub struct BorrowChecker {
    loans: Vec<Loan>,
}

impl BorrowChecker {
    pub fn loans(&self) -> &[Loan] { &self.loans }

    pub fn borrow(&mut self, place: impl Into<String>, reference: impl Into<String>, kind: LoanKind, region: u32) -> Result<(), String> {
        let place = place.into();
        let reference = reference.into();
        if self.loans.iter().any(|loan| loan.reference == reference) {
            return Err(format!("reference `{reference}` is already active"));
        }
        let conflicts = self.loans.iter().filter(|loan| loan.place == place).any(|loan| {
            kind == LoanKind::Mutable || loan.kind == LoanKind::Mutable
        });
        if conflicts {
            return Err(if kind == LoanKind::Mutable {
                format!("cannot mutably borrow `{place}` while another borrow is active")
            } else {
                format!("cannot immutably borrow `{place}` while it is mutably borrowed")
            });
        }
        self.loans.push(Loan { place, reference, kind, region });
        Ok(())
    }

    pub fn write(&self, place: &str) -> Result<(), String> {
        if self.loans.iter().any(|loan| loan.place == place) {
            Err(format!("cannot write to `{place}` while it is borrowed"))
        } else { Ok(()) }
    }

    pub fn release(&mut self, reference: &str) -> Result<(), String> {
        let index = self.loans.iter().position(|loan| loan.reference == reference)
            .ok_or_else(|| format!("reference `{reference}` is not active"))?;
        self.loans.remove(index);
        Ok(())
    }

    pub fn end_region(&mut self, region: u32) {
        self.loans.retain(|loan| loan.region != region);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_width_types_have_target_correct_sizes() {
        let env = TypeEnvironment::default();
        let target = TargetLayout::new(8);
        assert_eq!(env.layout(&Type::Int(IntWidth::U8), target).unwrap(), Layout { size: 1, alignment: 1 });
        assert_eq!(env.layout(&Type::Int(IntWidth::I32), target).unwrap(), Layout { size: 4, alignment: 4 });
        assert_eq!(env.layout(&Type::Int(IntWidth::Usize), target).unwrap(), Layout { size: 8, alignment: 8 });
    }

    #[test]
    fn slices_and_references_have_explicit_abi_layouts() {
        let env = TypeEnvironment::default();
        let target = TargetLayout::new(8);
        assert!(env.layout(&Type::byte_slice(), target).is_err());
        assert_eq!(env.layout(&Type::reference(Type::byte_slice()), target).unwrap().size, 16);
        assert_eq!(env.layout(&Type::reference(Type::Int(IntWidth::U8)), target).unwrap().size, 8);
        assert_eq!(env.layout(&Type::raw_pointer(Type::Int(IntWidth::U8)), target).unwrap().size, 8);
    }

    #[test]
    fn struct_layout_respects_alignment_and_padding() {
        let mut env = TypeEnvironment::default();
        env.define_struct(StructDef { name: "Pair".into(), repr_c: true, fields: vec![
            Field { name: "tag".into(), ty: Type::Int(IntWidth::U8) },
            Field { name: "value".into(), ty: Type::Int(IntWidth::U32) },
        ]}).unwrap();
        assert_eq!(env.layout(&Type::Named("Pair".into(), vec![]), TargetLayout::new(8)).unwrap(), Layout { size: 8, alignment: 4 });
    }

    #[test]
    fn trait_implementations_are_checked_and_resolvable() {
        let mut traits = TraitRegistry::default();
        traits.define_trait(writer_trait()).unwrap();
        let mut writer = writer_trait();
        let signature = writer.methods.remove("write").unwrap();
        traits.implement(TraitImpl { trait_name: "Writer".into(), for_type: Type::Named("Console".into(), vec![]), methods: BTreeMap::from([("write".into(), signature)]) }).unwrap();
        assert!(traits.resolve("Writer", &Type::Named("Console".into(), vec![])).is_some());
        assert!(traits.resolve("Writer", &Type::Named("File".into(), vec![])).is_none());
    }

    #[test]
    fn borrow_checker_enforces_shared_mutable_exclusivity() {
        let mut checker = BorrowChecker::default();
        checker.borrow("buffer", "first", LoanKind::Shared, 1).unwrap();
        checker.borrow("buffer", "second", LoanKind::Shared, 1).unwrap();
        assert!(checker.borrow("buffer", "writer", LoanKind::Mutable, 1).is_err());
        assert!(checker.write("buffer").is_err());
        checker.release("first").unwrap();
        checker.release("second").unwrap();
        checker.borrow("buffer", "writer", LoanKind::Mutable, 2).unwrap();
        assert!(checker.borrow("buffer", "reader", LoanKind::Shared, 2).is_err());
        checker.end_region(2);
        assert!(checker.write("buffer").is_ok());
    }
}
