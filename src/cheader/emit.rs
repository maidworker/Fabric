use std::collections::HashSet;
use std::fmt::Write;

use super::pre::Num;
use super::{CTy, Function, Model, RecordLayout, Variable};

const KEYWORDS: [&str; 20] = [
    "def", "end", "if", "else", "while", "return", "and", "or", "not", "true", "false", "nil", "use", "using", "as", "out", "emit", "for", "in", "to",
];

#[derive(Debug)]
enum Abi {
    Scalar(&'static str),
    Bool,
    Str,
    Ptr,
    Record(Vec<&'static str>),
}

fn scalar_name(bytes: u8, signed: bool) -> Option<&'static str> {
    Some(match (bytes, signed) {
        (1, true) => "i8",
        (2, true) => "i16",
        (4, true) => "i32",
        (8, true) => "i64",
        (1, false) => "u8",
        (2, false) => "u16",
        (4, false) => "u32",
        (8, false) => "u64",
        _ => return None,
    })
}

fn scalar_layout(name: &str) -> (u64, u64) {
    match name {
        "i8" | "u8" => (1, 1),
        "i16" | "u16" => (2, 2),
        "i32" | "u32" | "f32" => (4, 4),
        _ => (8, 8),
    }
}

fn ident(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_') && !KEYWORDS.contains(&text)
}

fn flatten(model: &Model, ty: &CTy, out: &mut Vec<&'static str>) -> Result<(), String> {
    match ty {
        CTy::Int { bytes, signed } => out.push(scalar_name(*bytes, *signed).ok_or("unsupported integer width")?),
        CTy::Bool => out.push("u8"),
        CTy::Char => out.push("i8"),
        CTy::Float(4) => out.push("f32"),
        CTy::Float(_) => out.push("f64"),
        CTy::Ptr(..) | CTy::Func(_) => out.push("ptr"),
        CTy::Enum(index) => flatten(model, &model.enums[*index].repr, out)?,
        CTy::Array(element, Some(count)) if *count <= 64 => {
            for _ in 0..*count {
                flatten(model, element, out)?;
            }
        }
        CTy::Record(index) => {
            let record = &model.records[*index];
            if record.is_union {
                return Err("a union passed by value is not supported".into());
            }
            if record.pack.is_some() {
                return Err("a packed struct passed by value is not supported".into());
            }
            if model.has_bitfields(*index) {
                return Err("a struct with bit-fields passed by value is not supported".into());
            }
            for field in record.fields.as_ref().ok_or("an incomplete struct is passed by value")? {
                flatten(model, &field.ty, out)?;
            }
        }
        other => return Err(format!("{other:?} cannot be passed by value")),
    }
    Ok(())
}

fn natural_size(fields: &[&str]) -> u64 {
    let (mut size, mut align) = (0u64, 1u64);
    for field in fields {
        let (bytes, alignment) = scalar_layout(field);
        size = size.div_ceil(alignment) * alignment + bytes;
        align = align.max(alignment);
    }
    size.div_ceil(align) * align
}

fn abi(model: &Model, ty: &CTy) -> Result<Abi, String> {
    Ok(match ty {
        CTy::Bool => Abi::Bool,
        CTy::Char => Abi::Scalar("i8"),
        CTy::Int { bytes, signed } => Abi::Scalar(scalar_name(*bytes, *signed).ok_or("unsupported integer width")?),
        CTy::Float(4) => Abi::Scalar("f32"),
        CTy::Float(_) => Abi::Scalar("f64"),
        CTy::Enum(index) => abi(model, &model.enums[*index].repr)?,
        CTy::Ptr(inner, true) if matches!(**inner, CTy::Char) => Abi::Str,
        CTy::Ptr(..) | CTy::Func(_) | CTy::Array(..) => Abi::Ptr,
        CTy::Record(index) => {
            let mut fields = Vec::new();
            flatten(model, ty, &mut fields)?;
            let (size, _) = model.layout(ty)?;
            if natural_size(&fields) != size {
                return Err("its layout differs from the natural C layout".into());
            }
            let _ = index;
            Abi::Record(fields)
        }
        CTy::LongDouble => return Err("long double is not supported".into()),
        CTy::Opaque(name) => return Err(format!("`{name}` is an incomplete type")),
        CTy::Void => return Err("void has no value".into()),
    })
}

fn abi_text(abi: &Abi) -> String {
    match abi {
        Abi::Scalar(name) => (*name).to_string(),
        Abi::Bool => "bool".into(),
        Abi::Str => "str".into(),
        Abi::Ptr => "ptr".into(),
        Abi::Record(fields) => format!("{{{}}}", fields.join(",")),
    }
}

fn label(name: Option<&str>, index: usize, used: &mut HashSet<String>) -> String {
    let mut base: String = name
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if base.is_empty() || base.starts_with(|c: char| c.is_ascii_digit()) {
        base = format!("arg{index}");
    }
    if KEYWORDS.contains(&base.as_str()) || base == "lib" {
        base.push('_');
    }
    while !used.insert(base.clone()) {
        base.push('_');
    }
    base
}

fn string_literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn function(model: &Model, namespace: &str, item: &Function, extra: Option<usize>) -> Result<String, String> {
    if item.ty.variadic != extra.is_some() {
        return Err("a variadic function needs the number of extra arguments".into());
    }
    let mut used = HashSet::new();
    let mut params = vec!["$lib $[bridge::Lib]".to_string()];
    let mut types = Vec::new();
    let mut args = Vec::new();
    let mut returns = String::new();
    let mut tail = String::new();
    let mut signature_tail = String::new();
    match &item.ty.ret {
        CTy::Void => {}
        other => {
            let result = abi(model, other).map_err(|error| format!("return type: {error}"))?;
            signature_tail = format!(" -> {}", abi_text(&result));
            match result {
                Abi::Record(_) if extra.is_some() => return Err("a variadic function that returns a struct is not supported".into()),
                Abi::Record(_) => {
                    let name = label(Some("result"), 0, &mut used);
                    params.push(format!("${name} $[raw::Block]"));
                    args.push(format!("${name}"));
                }
                Abi::Bool => returns = " -> $[bool]".into(),
                Abi::Str => returns = " -> $[string]".into(),
                Abi::Scalar(_) | Abi::Ptr => returns = " -> $[number]".into(),
            }
        }
    }
    for (index, param) in item.ty.params.iter().enumerate() {
        let kind = abi(model, &param.ty).map_err(|error| format!("parameter {}: {error}", index + 1))?;
        let name = label(param.name.as_deref(), index + 1, &mut used);
        if extra.is_some() && matches!(kind, Abi::Record(_)) {
            return Err("a variadic function with a struct parameter is not supported".into());
        }
        let annotation = match kind {
            Abi::Scalar(_) => " $[number]",
            Abi::Bool => " $[bool]",
            Abi::Str => " $[string]",
            Abi::Ptr => "",
            Abi::Record(_) => " $[raw::Block]",
        };
        params.push(format!("${name}{annotation}"));
        args.push(format!("${name}"));
        types.push(abi_text(&kind));
    }
    let mut signature_value = string_literal(&format!("{}({}){}", item.name, types.join(", "), signature_tail));
    if let Some(count) = extra {
        let mut listed = types.clone();
        listed.push("...".into());
        let mut dynamic = Vec::new();
        for index in 1..=count {
            let kind = label(Some(&format!("type{index}")), index, &mut used);
            let value = label(Some(&format!("value{index}")), index, &mut used);
            params.push(format!("${kind} $[string]"));
            params.push(format!("${value}"));
            listed.push("{}".into());
            dynamic.push(format!("${kind}"));
            args.push(format!("${value}"));
        }
        let text = string_literal(&format!("{}({}){}", item.name, listed.join(", "), signature_tail));
        signature_value = if count == 0 { text } else { format!("str::format({text}, {})", dynamic.join(", ")) };
    }
    let call = format!(
        "bridge::call($lib, {}{}{})",
        signature_value,
        if args.is_empty() { "" } else { ", " },
        args.join(", ")
    );
    if returns.is_empty() {
        tail.push_str(&format!("    {call}\n"));
    } else {
        tail.push_str(&format!("    return {call}\n"));
    }
    let suffix = extra.map_or(String::new(), |count| format!("_v{count}"));
    Ok(format!("def {namespace}::{}{suffix}({}){returns} :: {{\n{tail}}}\n\n", item.name, params.join(", ")))
}

fn variable(model: &Model, namespace: &str, item: &Variable, used: &mut HashSet<String>, notes: &mut Vec<String>, out: &mut String) {
    let name = &item.name;
    let quoted = string_literal(name);
    let address = format!("bridge::symbol($lib, ->name:{quoted})");
    let mut claim = |function: String| used.insert(format!("{namespace}::{function}"));
    if claim(format!("address_{name}")) {
        let _ = writeln!(out, "def {namespace}::address_{name}($lib $[bridge::Lib]) -> $[number] :: {{\n    return {address}\n}}\n");
    }
    let kind = match abi(model, &item.ty) {
        Ok(Abi::Scalar(scalar)) => scalar,
        Ok(Abi::Bool) => "bool",
        Ok(Abi::Str) => "str",
        Ok(Abi::Ptr) if !matches!(item.ty, CTy::Array(..)) => "ptr",
        _ => {
            notes.push(format!("global variable `{name}` is not a scalar; use {namespace}::address_{name} with bridge::peek and bridge::poke"));
            return;
        }
    };
    let annotation = match kind {
        "bool" => "$[bool]",
        "str" => "$[string]",
        _ => "$[number]",
    };
    if claim(format!("get_{name}")) {
        let _ = writeln!(
            out,
            "def {namespace}::get_{name}($lib $[bridge::Lib]) -> {annotation} :: {{\n    return bridge::peek(->address:{address}, ->type:\"{kind}\")\n}}\n"
        );
    }
    if kind != "str" && !item.constant && claim(format!("set_{name}")) {
        let _ = writeln!(
            out,
            "def {namespace}::set_{name}($lib $[bridge::Lib], $value {annotation}) :: {{\n    bridge::poke(->address:{address}, ->type:\"{kind}\", ->value:$value)\n}}\n"
        );
    }
}

struct Leaf {
    path: String,
    offset: u64,
    scalar: &'static str,
    count: Option<u64>,
    bits: Option<(u32, u32, bool)>,
}

fn leaves(model: &Model, layout: &RecordLayout, prefix: &str, base: u64, depth: usize, out: &mut Vec<Leaf>, notes: &mut Vec<String>) {
    for field in &layout.fields {
        let path = if prefix.is_empty() { field.name.clone() } else { format!("{prefix}_{}", field.name) };
        if let Some((shift, width)) = field.bits {
            let storage = match &field.ty {
                CTy::Int { bytes, signed } => scalar_name(*bytes, *signed).map(|name| (name, *signed)),
                CTy::Bool => Some(("u8", false)),
                CTy::Char => Some(("i8", true)),
                CTy::Enum(index) => match &model.enums[*index].repr {
                    CTy::Int { bytes, signed } => scalar_name(*bytes, *signed).map(|name| (name, *signed)),
                    _ => None,
                },
                _ => None,
            };
            match storage {
                Some((name, signed)) if scalar_layout(name).0 <= 4 => {
                    out.push(Leaf { path, offset: base + field.offset, scalar: name, count: None, bits: Some((shift, width, signed)) })
                }
                _ => notes.push(format!("bit-field `{path}` is stored in a unit wider than 32 bits and has no accessor")),
            }
            continue;
        }
        let (element, count) = match &field.ty {
            CTy::Array(element, count) => ((**element).clone(), Some(*count)),
            other => (other.clone(), None),
        };
        match &element {
            CTy::Record(inner) if count.is_none() && depth < 4 => match model.record_layout(*inner) {
                Ok(inner_layout) => leaves(model, &inner_layout, &path, base + field.offset, depth + 1, out, notes),
                Err(error) => notes.push(format!("field `{path}`: {error}")),
            },
            CTy::Record(_) | CTy::Array(..) | CTy::Void | CTy::Func(_) | CTy::LongDouble | CTy::Opaque(_) => {
                notes.push(format!("field `{path}` has no accessor"));
            }
            scalar => {
                let name = match scalar {
                    CTy::Int { bytes, signed } => scalar_name(*bytes, *signed),
                    CTy::Bool => Some("u8"),
                    CTy::Char => Some("i8"),
                    CTy::Float(4) => Some("f32"),
                    CTy::Float(_) => Some("f64"),
                    CTy::Ptr(..) => Some("u64"),
                    CTy::Enum(index) => match &model.enums[*index].repr {
                        CTy::Int { bytes, signed } => scalar_name(*bytes, *signed),
                        _ => None,
                    },
                    _ => None,
                };
                match name {
                    Some(name) => out.push(Leaf { path, offset: base + field.offset, scalar: name, count: count.flatten(), bits: None }),
                    None => notes.push(format!("field `{path}` has no accessor")),
                }
            }
        }
    }
}

fn record_helpers(model: &Model, namespace: &str, index: usize, name: &str, used: &mut HashSet<String>, notes: &mut Vec<String>, out: &mut String) {
    let layout = match model.record_layout(index) {
        Ok(layout) => layout,
        Err(error) => {
            notes.push(format!("struct `{name}` has no helpers: {error}"));
            return;
        }
    };
    let mut claim = |function: &str| used.insert(format!("{namespace}::{function}"));
    if claim(&format!("{name}_sizeof")) {
        let _ = writeln!(out, "def {namespace}::{name}_sizeof() -> $[number] :: {{\n    return {}\n}}\n", layout.size);
        let _ = writeln!(out, "def {namespace}::{name}_alignof() -> $[number] :: {{\n    return {}\n}}\n", layout.align);
    }
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    leaves(model, &layout, "", 0, 0, &mut found, &mut skipped);
    for note in skipped {
        notes.push(format!("struct `{name}`: {note}"));
    }
    if model.records[index].pack.is_some() {
        notes.push(format!("struct `{name}` is packed; offsets follow the packed layout"));
    }
    for leaf in found {
        let function_base = format!("{name}_{}", leaf.path);
        if !ident(&function_base) {
            continue;
        }
        if !claim(&function_base) {
            notes.push(format!("`{namespace}::{function_base}` collides with another name"));
            continue;
        }
        let (element, _) = scalar_layout(leaf.scalar);
        let _ = writeln!(out, "def {namespace}::{function_base}() -> $[number] :: {{\n    return {}\n}}\n", leaf.offset);
        if let Some((shift, width, signed)) = leaf.bits {
            let storage_bits = element * 8;
            let unsigned = leaf.scalar.replacen('i', "u", 1);
            let mask = (1u64 << width) - 1;
            let whole = (1u64 << storage_bits) - 1;
            let clear = whole & !(mask << shift);
            let at = format!("$base + {}", leaf.offset);
            let sign = if signed {
                format!("    if $field >= {} :: {{\n        return $field - {}\n    }}\n", 1u64 << (width - 1), 1u64 << width)
            } else {
                String::new()
            };
            if claim(&format!("{name}_get_{}", leaf.path)) {
                let _ = writeln!(
                    out,
                    "def {namespace}::{name}_get_{}($block $[raw::Block], $base $[number]) -> $[number] :: {{\n    $unit = raw::load(->block:$block, ->offset:{at}, ->type:\"{unsigned}\")\n    $field = raw::bit_and(->a:raw::shift_right(->value:$unit, ->bits:{shift}, ->width:{storage_bits}), ->b:{mask}, ->width:{storage_bits})\n{sign}    return $field\n}}\n",
                    leaf.path
                );
            }
            if claim(&format!("{name}_set_{}", leaf.path)) {
                let _ = writeln!(
                    out,
                    "def {namespace}::{name}_set_{}($block $[raw::Block], $base $[number], $value $[number]) :: {{\n    $unit = raw::load(->block:$block, ->offset:{at}, ->type:\"{unsigned}\")\n    $kept = raw::bit_and(->a:$unit, ->b:{clear}, ->width:{storage_bits})\n    $bits = raw::wrap(->value:$value, ->width:{storage_bits})\n    $moved = raw::shift_left(->value:raw::bit_and(->a:$bits, ->b:{mask}, ->width:{storage_bits}), ->bits:{shift}, ->width:{storage_bits})\n    raw::store(->block:$block, ->offset:{at}, ->type:\"{unsigned}\", ->value:raw::bit_or(->a:$kept, ->b:$moved, ->width:{storage_bits}))\n}}\n",
                    leaf.path
                );
            }
            continue;
        }
        let target = |index_term: &str| {
            if leaf.count.is_some() {
                format!("$base + {} + {index_term} * {element}", leaf.offset)
            } else {
                format!("$base + {}", leaf.offset)
            }
        };
        let (index_param, guard) = match leaf.count {
            Some(count) => (
                ", $index $[number]",
                format!(
                    "    if $index < 0 or $index >= {count} :: {{\n        host::fail(->message:{})\n    }}\n",
                    string_literal(&format!("{name}.{} has {count} element(s)", leaf.path))
                ),
            ),
            None => ("", String::new()),
        };
        let at = target("$index");
        if claim(&format!("{name}_get_{}", leaf.path)) {
            let _ = writeln!(
                out,
                "def {namespace}::{name}_get_{}($block $[raw::Block], $base $[number]{index_param}) -> $[number] :: {{\n{guard}    return raw::load(->block:$block, ->offset:{at}, ->type:\"{}\")\n}}\n",
                leaf.path, leaf.scalar
            );
        }
        if claim(&format!("{name}_set_{}", leaf.path)) {
            let _ = writeln!(
                out,
                "def {namespace}::{name}_set_{}($block $[raw::Block], $base $[number]{index_param}, $value $[number]) :: {{\n{guard}    raw::store(->block:$block, ->offset:{at}, ->type:\"{}\", ->value:$value)\n}}\n",
                leaf.path, leaf.scalar
            );
        }
    }
}

pub fn generate(model: &Model, namespace: &str, library: Option<&str>, source: &str) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut notes = model.notes.clone();
    let _ = writeln!(out, "^ generated by `fabric bind` from {source}");
    let _ = writeln!(out, "^ functions take the open library first: {namespace}::name($lib, ->param:value)\n");
    let mut used: HashSet<String> = HashSet::new();
    if let Some(library) = library {
        let _ = writeln!(out, "def {namespace}::library() -> $[string] :: {{\n    return {}\n}}\n", string_literal(library));
        used.insert(format!("{namespace}::library"));
    }
    let mut constants = 0;
    for constant in model.constants.iter().filter(|c| c.export) {
        if !ident(&constant.name) {
            notes.push(format!("constant `{}` has a name Fabric cannot use", constant.name));
            continue;
        }
        if !used.insert(format!("{namespace}::{}", constant.name)) {
            continue;
        }
        let (annotation, literal) = match &constant.value {
            Num::Int(value) if value.unsigned_abs() <= 9_007_199_254_740_992 => ("$[number]", value.to_string()),
            Num::Int(value) => {
                notes.push(format!("constant `{}` = {value} is beyond 2^53 and was not exported", constant.name));
                continue;
            }
            Num::Float(value) if value.is_finite() => ("$[number]", format!("{value:?}")),
            Num::Float(_) => continue,
            Num::Str(text) => ("$[string]", string_literal(text)),
        };
        constants += 1;
        let _ = writeln!(out, "def {namespace}::{}() -> {annotation} :: {{\n    return {literal}\n}}\n", constant.name);
    }
    let mut helpers = 0;
    let by_name = model.names();
    let mut done = HashSet::new();
    for (index, record) in model.records.iter().enumerate() {
        let Some(name) = record.name.as_ref().or(record.tag.as_ref()) else { continue };
        if !record.export || record.fields.is_none() || !ident(name) || by_name.get(name) != Some(&index) || !done.insert(name.clone()) {
            continue;
        }
        helpers += 1;
        record_helpers(model, namespace, index, name, &mut used, &mut notes, &mut out);
    }
    let mut wrapped = 0;
    for item in &model.functions {
        if !ident(&item.name) {
            notes.push(format!("function `{}` has a name Fabric cannot use", item.name));
            continue;
        }
        if !used.insert(format!("{namespace}::{}", item.name)) {
            notes.push(format!("function `{}` collides with another name", item.name));
            continue;
        }
        let counts: Vec<Option<usize>> = if item.ty.variadic { (0..=4).map(Some).collect() } else { vec![None] };
        for extra in counts {
            if let Some(count) = extra {
                if count > 0 && !used.insert(format!("{namespace}::{}_v{count}", item.name)) {
                    notes.push(format!("function `{}_v{count}` collides with another name", item.name));
                    continue;
                }
            }
            match function(model, namespace, item, extra) {
                Ok(text) => {
                    wrapped += 1;
                    out.push_str(&text);
                }
                Err(reason) => {
                    notes.push(format!("function `{}` skipped: {reason}", item.name));
                    break;
                }
            }
        }
    }
    let mut globals = 0;
    for item in &model.variables {
        if !ident(&item.name) {
            notes.push(format!("global variable `{}` has a name Fabric cannot use", item.name));
            continue;
        }
        globals += 1;
        variable(model, namespace, item, &mut used, &mut notes, &mut out);
    }
    notes.push(format!("{wrapped} function(s), {constants} constant(s), {helpers} struct(s), {globals} global variable(s) generated"));
    (out, notes)
}
