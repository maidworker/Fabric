use std::rc::Rc;

use crate::bytecode::Name;
use crate::types::{user_type, Scalar, Ty};
use crate::value::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: Name,
    pub ty: Option<Ty>,
    pub default: Option<Value>,
    pub storage: Option<Scalar>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub name: Name,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Struct(Vec<Field>),
    Enum(Vec<Variant>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeInfo {
    pub name: Name,
    pub body: Body,
}

impl TypeInfo {
    pub fn ty(&self) -> Ty {
        user_type(&self.name)
    }

    pub fn fields(&self) -> &[Field] {
        match &self.body {
            Body::Struct(fields) => fields,
            Body::Enum(_) => &[],
        }
    }

    pub fn variants(&self) -> &[Variant] {
        match &self.body {
            Body::Enum(variants) => variants,
            Body::Struct(_) => &[],
        }
    }

    pub fn variant_index(&self, name: &str) -> Option<usize> {
        self.variants().iter().position(|variant| &*variant.name == name)
    }

    pub fn is_enum(&self) -> bool {
        matches!(self.body, Body::Enum(_))
    }
}

pub const RESULT: &str = "result";

pub fn result_info() -> Rc<TypeInfo> {
    thread_local! {
        static INFO: Rc<TypeInfo> = Rc::new(TypeInfo {
            name: RESULT.into(),
            body: Body::Enum(vec![
                Variant { name: "ok".into(), fields: vec![Field { name: "value".into(), ty: None, default: None, storage: None }] },
                Variant { name: "fail".into(), fields: vec![Field { name: "message".into(), ty: Some(Ty::Str), default: None, storage: None }] },
            ]),
        });
    }
    INFO.with(Rc::clone)
}

pub fn result_ty() -> Ty {
    user_type(RESULT)
}

pub fn offset_of(fields: &[Field]) -> Option<(Vec<usize>, usize, usize)> {
    layout_of(fields, false, 1)
}

pub fn layout_of(fields: &[Field], packed: bool, minimum: usize) -> Option<(Vec<usize>, usize, usize)> {
    let mut offsets = Vec::with_capacity(fields.len());
    let mut at = 0usize;
    let mut widest = 1usize;
    for field in fields {
        let size = match (field.storage, field.ty) {
            (Some(scalar), _) => scalar.size(),
            (None, Some(Ty::Vec(kind))) if kind.lanes() == 4 => 16,
            _ => return None,
        };
        let align = if packed { 1 } else { size };
        at = at.div_ceil(align) * align;
        offsets.push(at);
        at += size;
        widest = widest.max(align);
    }
    widest = widest.max(minimum);
    Some((offsets, at.div_ceil(widest) * widest, widest))
}
