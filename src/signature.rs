use std::fmt;

use crate::types::Ty;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CType {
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
    Bool,
    Str,
    Ptr,
    Rec(u8),
}

impl CType {
    pub fn parse(word: &str) -> Option<CType> {
        Some(match word {
            "i8" => CType::I8,
            "i16" => CType::I16,
            "i32" => CType::I32,
            "i64" => CType::I64,
            "u8" => CType::U8,
            "u16" => CType::U16,
            "u32" => CType::U32,
            "u64" => CType::U64,
            "f32" => CType::F32,
            "f64" => CType::F64,
            "bool" => CType::Bool,
            "str" => CType::Str,
            "ptr" => CType::Ptr,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            CType::I8 => "i8",
            CType::I16 => "i16",
            CType::I32 => "i32",
            CType::I64 => "i64",
            CType::U8 => "u8",
            CType::U16 => "u16",
            CType::U32 => "u32",
            CType::U64 => "u64",
            CType::F32 => "f32",
            CType::F64 => "f64",
            CType::Bool => "bool",
            CType::Str => "str",
            CType::Ptr => "ptr",
            CType::Rec(_) => "struct",
        }
    }

    pub fn accepts(self, actual: Ty) -> bool {
        match self {
            CType::Ptr | CType::Rec(_) => matches!(actual, Ty::Num | Ty::Any | Ty::Handle(crate::types::HKind::Block)),
            _ => self.ty().accepts(actual),
        }
    }

    pub fn ty(self) -> Ty {
        match self {
            CType::Bool => Ty::Bool,
            CType::Str => Ty::Str,
            CType::Rec(_) => Ty::Any,
            _ => Ty::Num,
        }
    }

    pub fn range(self) -> Option<(f64, f64)> {
        match self {
            CType::I8 => Some((i8::MIN as f64, i8::MAX as f64)),
            CType::I16 => Some((i16::MIN as f64, i16::MAX as f64)),
            CType::I32 => Some((i32::MIN as f64, i32::MAX as f64)),
            CType::I64 => Some((-EXACT, EXACT)),
            CType::U8 => Some((0.0, u8::MAX as f64)),
            CType::U16 => Some((0.0, u16::MAX as f64)),
            CType::U32 => Some((0.0, u32::MAX as f64)),
            CType::U64 => Some((0.0, EXACT)),
            _ => None,
        }
    }
}

pub const EXACT: f64 = 9_007_199_254_740_992.0;

impl fmt::Display for CType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub name: String,
    pub params: Vec<CType>,
    pub ret: Option<CType>,
    pub records: Vec<Vec<CType>>,
    pub fixed: Option<usize>,
}

impl Signature {
    pub fn ret_ty(&self) -> Ty {
        match self.ret {
            Some(CType::Rec(_)) | None => Ty::Nil,
            Some(ctype) => ctype.ty(),
        }
    }

    pub fn returns_record(&self) -> bool {
        matches!(self.ret, Some(CType::Rec(_)))
    }

    pub fn arg_types(&self) -> Vec<CType> {
        let mut types = Vec::with_capacity(self.params.len() + 1);
        if self.returns_record() {
            types.push(CType::Ptr);
        }
        types.extend(self.params.iter().copied());
        types
    }
}

fn identifier(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn ctype(word: &str, what: &str, records: &mut Vec<Vec<CType>>) -> Result<CType, String> {
    let word = word.trim();
    if let Some(inner) = word.strip_prefix('{') {
        let inner = inner.strip_suffix('}').ok_or_else(|| format!("unterminated `{{` in {what} type `{word}`"))?;
        let mut fields = Vec::new();
        for part in inner.split(',') {
            let part = part.trim();
            match CType::parse(part) {
                Some(CType::Str) | None => {
                    return Err(format!("unknown field type `{part}` in {what} struct; expected a number type, bool or ptr"))
                }
                Some(field) => fields.push(field),
            }
        }
        if fields.is_empty() {
            return Err(format!("a {what} struct needs at least one field"));
        }
        let index = match records.iter().position(|known| *known == fields) {
            Some(index) => index,
            None => {
                records.push(fields);
                records.len() - 1
            }
        };
        return u8::try_from(index).map(CType::Rec).map_err(|_| "too many distinct struct types in one signature".to_string());
    }
    CType::parse(word).ok_or_else(|| {
        if word.is_empty() {
            format!("missing {what} type")
        } else {
            format!("unknown {what} type `{word}`; expected one of i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 bool str ptr or a struct like {{f32,f32}}")
        }
    })
}

fn split_top(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

pub fn parse(text: &str) -> Result<Signature, String> {
    let text = text.trim();
    let open = text.find('(').ok_or("expected `name(types) -> type`, found no `(`")?;
    let name = text[..open].trim();
    if !identifier(name) {
        return Err(format!("`{name}` is not a valid C symbol name"));
    }
    let close = text.rfind(')').ok_or("missing closing `)`")?;
    if close < open {
        return Err("missing closing `)`".into());
    }
    let inside = text[open + 1..close].trim();
    let mut records = Vec::new();
    let mut params = Vec::new();
    let mut fixed = None;
    if !inside.is_empty() {
        for word in split_top(inside) {
            if word.trim() == "struct" {
                return Err("write a struct parameter as `{type,type}`".into());
            }
            if word.trim() == "..." {
                if fixed.is_some() {
                    return Err("`...` appears twice".into());
                }
                fixed = Some(params.len());
                continue;
            }
            let parsed = ctype(word, "parameter", &mut records)?;
            if fixed.is_some() {
                match parsed {
                    CType::I32 | CType::U32 | CType::I64 | CType::U64 | CType::F64 | CType::Str | CType::Ptr => {}
                    CType::Rec(_) => return Err("a struct cannot be passed through `...`".into()),
                    CType::F32 => return Err("C widens f32 to f64 in `...`; write f64".into()),
                    other => return Err(format!("C widens {other} to int in `...`; write i32 (or u32)")),
                }
            }
            params.push(parsed);
        }
    }
    let tail = text[close + 1..].trim();
    let ret = if tail.is_empty() {
        None
    } else {
        let word = tail
            .strip_prefix("->")
            .ok_or_else(|| format!("expected `->` after `)`, found `{tail}`"))?
            .trim();
        if word == "void" { None } else { Some(ctype(word, "return", &mut records)?) }
    };
    Ok(Signature { name: name.to_string(), params, ret, records, fixed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_parameters_and_return() {
        let signature = parse("add(i32, i32) -> i32").unwrap();
        assert_eq!(signature.name, "add");
        assert_eq!(signature.params, vec![CType::I32, CType::I32]);
        assert_eq!(signature.ret, Some(CType::I32));
        assert_eq!(signature.ret_ty(), Ty::Num);
    }

    #[test]
    fn return_defaults_to_void() {
        assert_eq!(parse("tick()").unwrap().ret, None);
        assert_eq!(parse("tick() -> void").unwrap().ret_ty(), Ty::Nil);
    }

    #[test]
    fn strings_and_bools_map_to_fabric_types() {
        let signature = parse("name(str, bool) -> str").unwrap();
        assert_eq!(signature.params[0].ty(), Ty::Str);
        assert_eq!(signature.params[1].ty(), Ty::Bool);
        assert_eq!(signature.ret_ty(), Ty::Str);
    }

    #[test]
    fn variadic_signatures_mark_where_the_fixed_part_ends() {
        let signature = parse("printf(str, ..., i32, f64) -> i32").unwrap();
        assert_eq!(signature.params, vec![CType::Str, CType::I32, CType::F64]);
        assert_eq!(signature.fixed, Some(1));
        assert_eq!(parse("add(i32) -> i32").unwrap().fixed, None);
        for text in ["f(..., f32)", "f(..., u8)", "f(..., bool)", "f(..., ..., i32)", "f(..., {i32,i32})"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn rejects_malformed_signatures() {
        for text in ["add", "add(i32", "(i32)", "add(i32,) -> i32", "add(int) -> i32", "add(i32) i32", "add(i32) -> ", "a b(i32)", "add(void)"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn struct_types_are_brace_groups() {
        let signature = parse("move(ptr, {f32,f32}, i32) -> {f32,f32}").unwrap();
        assert_eq!(signature.params[1], CType::Rec(0));
        assert_eq!(signature.ret, Some(CType::Rec(0)));
        assert_eq!(signature.records, vec![vec![CType::F32, CType::F32]]);
        assert!(signature.returns_record());
        assert_eq!(signature.arg_types(), vec![CType::Ptr, CType::Ptr, CType::Rec(0), CType::I32]);
        assert!(parse("f({}) -> i32").is_err());
        assert!(parse("f({str}) -> i32").is_err());
        assert!(parse("f({f32,{f32}}) -> i32").is_err());
    }

    #[test]
    fn integer_ranges_are_exposed() {
        assert_eq!(CType::U8.range(), Some((0.0, 255.0)));
        assert_eq!(CType::F64.range(), None);
    }
}
