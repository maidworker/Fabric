use std::collections::HashMap;

use super::pre::{apply, expand_body, Item, Num, Output, Tok};
use super::{long_bytes, CTy, Constant, EnumDecl, Field, FuncTy, Function, Model, Param, Record, Variable};

#[derive(Clone, Default)]
struct Spec {
    ty: Option<CTy>,
    is_const: bool,
    typedef: bool,
    extern_: bool,
    static_: bool,
    inline: bool,
    packed: bool,
}

enum Mod {
    Ptr(bool),
    Array(Option<u64>),
    Func(Vec<Param>, bool),
}

struct Parser {
    items: Vec<Item>,
    at: usize,
    pragmas: Vec<(usize, Option<u32>)>,
    model: Model,
    typedefs: HashMap<String, CTy>,
    tags: HashMap<String, usize>,
    enum_tags: HashMap<String, usize>,
    consts: HashMap<String, Num>,
    last_export: bool,
}

const SKIPPED_WORDS: [&str; 17] = [
    "volatile", "restrict", "__restrict", "__restrict__", "_Atomic", "__const", "__volatile__", "_Nonnull", "_Nullable", "__extension__",
    "register", "auto", "_Thread_local", "__thread", "_Noreturn", "__cdecl", "__stdcall",
];

const ATTRIBUTE_WORDS: [&str; 8] = ["__attribute__", "__attribute", "__declspec", "__asm__", "__asm", "asm", "_Alignas", "__pragma"];

const TYPE_WORDS: [&str; 12] = ["void", "char", "short", "int", "long", "signed", "unsigned", "float", "double", "_Bool", "__int128", "_Complex"];

fn is_type_word(word: &str) -> bool {
    TYPE_WORDS.contains(&word) || matches!(word, "struct" | "union" | "enum" | "const" | "__signed__")
}

impl Parser {
    fn tok(&self) -> Option<&Tok> {
        self.items.get(self.at).map(|item| &item.tok)
    }

    fn tok_at(&self, ahead: usize) -> Option<&Tok> {
        self.items.get(self.at + ahead).map(|item| &item.tok)
    }

    fn punct(&self, text: &str) -> bool {
        matches!(self.tok(), Some(Tok::Punct(p)) if p == text)
    }

    fn punct_at(&self, ahead: usize, text: &str) -> bool {
        matches!(self.tok_at(ahead), Some(Tok::Punct(p)) if p == text)
    }

    fn word(&self) -> Option<&str> {
        match self.tok() {
            Some(Tok::Ident(word)) => Some(word),
            _ => None,
        }
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.punct(text) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, text: &str) -> Result<(), String> {
        if self.eat(text) {
            Ok(())
        } else {
            Err(format!("expected `{text}`, found {}", self.describe()))
        }
    }

    fn describe(&self) -> String {
        self.tok().map_or("the end of the file".to_string(), |tok| format!("`{}`", tok.text()))
    }

    fn eof(&self) -> bool {
        self.at >= self.items.len()
    }

    fn line(&self) -> u32 {
        self.items.get(self.at).or(self.items.last()).map_or(0, |item| item.line)
    }

    fn note(&mut self, message: String) {
        let line = self.line();
        self.model.notes.push(format!("line {line}: {message}"));
    }

    fn pack_here(&self, position: usize) -> Option<u32> {
        self.pragmas.iter().rev().find(|(at, _)| *at <= position).and_then(|(_, value)| *value)
    }

    fn skip_balanced(&mut self, open: &str, close: &str) {
        let mut depth = 0;
        while let Some(tok) = self.tok() {
            if tok.is(open) && matches!(tok, Tok::Punct(_)) {
                depth += 1;
            } else if tok.is(close) && matches!(tok, Tok::Punct(_)) {
                depth -= 1;
                if depth == 0 {
                    self.at += 1;
                    return;
                }
            }
            self.at += 1;
        }
    }

    fn skip_attribute(&mut self) -> bool {
        self.at += 1;
        let start = self.at;
        if self.punct("(") {
            self.skip_balanced("(", ")");
        }
        self.items[start..self.at].iter().any(|item| matches!(&item.tok, Tok::Ident(word) if word == "packed" || word == "__packed__"))
    }

    fn skip_trailing(&mut self) -> bool {
        let mut packed = false;
        loop {
            match (self.word().map(str::to_string), self.punct_at(1, "(")) {
                (Some(word), _) if ATTRIBUTE_WORDS.contains(&word.as_str()) => packed |= self.skip_attribute(),
                (Some(word), true) if !self.typedefs.contains_key(&word) && !is_type_word(&word) => {
                    self.at += 1;
                    self.skip_balanced("(", ")");
                }
                _ => return packed,
            }
        }
    }

    fn skip_block(&mut self) {
        self.skip_balanced("{", "}");
    }

    fn recover(&mut self, start: usize) {
        let mut depth = 0i32;
        while let Some(tok) = self.tok() {
            match tok {
                Tok::Punct(p) if p == "{" => depth += 1,
                Tok::Punct(p) if p == "}" => {
                    depth -= 1;
                    if depth <= 0 {
                        self.at += 1;
                        return;
                    }
                }
                Tok::Punct(p) if p == ";" && depth <= 0 => {
                    self.at += 1;
                    return;
                }
                _ => {}
            }
            self.at += 1;
        }
        if self.at == start {
            self.at += 1;
        }
    }

    fn translation_unit(&mut self) {
        while !self.eof() {
            let start = self.at;
            if let Err(error) = self.external() {
                let near: Vec<String> = self.items[start..(start + 6).min(self.items.len())].iter().map(|item| item.tok.text()).collect();
                self.note(format!("skipped a declaration near `{}`: {error}", near.join(" ")));
                if self.at == start {
                    self.at += 1;
                }
                self.recover(start);
            }
        }
    }

    fn external(&mut self) -> Result<(), String> {
        if self.eat(";") || self.eat("}") {
            return Ok(());
        }
        if self.word() == Some("extern") && matches!(self.tok_at(1), Some(Tok::Str(_))) {
            self.at += 2;
            if self.eat("{") {
                return Ok(());
            }
        }
        if matches!(self.word(), Some("_Static_assert" | "static_assert")) {
            self.at += 1;
            self.skip_balanced("(", ")");
            self.eat(";");
            return Ok(());
        }
        let export = self.items[self.at].export;
        self.last_export = export;
        let spec = self.specifiers()?;
        if self.eat(";") {
            return Ok(());
        }
        let base = spec.ty.clone().ok_or("expected a type")?;
        loop {
            let (name, ty) = self.declarator(base.clone(), spec.is_const)?;
            let packed = self.skip_trailing();
            let _ = packed;
            let name = name.ok_or("a declaration needs a name")?;
            if spec.typedef {
                if let CTy::Record(index) = &ty {
                    let record = &mut self.model.records[*index];
                    if record.name.is_none() && record.tag.is_none() {
                        record.name = Some(name.clone());
                    }
                }
                self.typedefs.insert(name, ty);
            } else if let CTy::Func(function) = ty {
                if self.punct("{") {
                    self.skip_block();
                    return Ok(());
                }
                if export && !spec.static_ && !spec.inline && !self.model.functions.iter().any(|known| known.name == name) {
                    self.model.functions.push(Function { name, ty: *function });
                }
            } else if spec.extern_ && export {
                self.model.variables.push(Variable { name, ty: ty.clone(), constant: spec.is_const });
            }
            if self.eat("=") {
                let mut depth = 0;
                while let Some(tok) = self.tok() {
                    match tok {
                        Tok::Punct(p) if matches!(p.as_str(), "(" | "{" | "[") => depth += 1,
                        Tok::Punct(p) if matches!(p.as_str(), ")" | "}" | "]") => depth -= 1,
                        Tok::Punct(p) if (p == "," || p == ";") && depth == 0 => break,
                        _ => {}
                    }
                    self.at += 1;
                }
            }
            if self.eat(",") {
                continue;
            }
            self.expect(";")?;
            return Ok(());
        }
    }

    fn specifiers(&mut self) -> Result<Spec, String> {
        let mut spec = Spec::default();
        let mut base: Option<&'static str> = None;
        let mut longs = 0;
        let mut short = false;
        let mut signed: Option<bool> = None;
        let mut seen = false;
        loop {
            let Some(word) = self.word().map(str::to_string) else { break };
            let word = word.as_str();
            match word {
                "typedef" => spec.typedef = true,
                "extern" => spec.extern_ = true,
                "static" => spec.static_ = true,
                "inline" | "__inline" | "__inline__" => spec.inline = true,
                "const" => spec.is_const = true,
                _ if SKIPPED_WORDS.contains(&word) => {}
                _ if ATTRIBUTE_WORDS.contains(&word) => {
                    spec.packed |= self.skip_attribute();
                    continue;
                }
                "void" => base = Some("void"),
                "char" => base = Some("char"),
                "int" => base = Some("int"),
                "float" => base = Some("float"),
                "double" => base = Some("double"),
                "_Bool" => base = Some("bool"),
                "__int128" => base = Some("int128"),
                "_Complex" => base = Some("complex"),
                "short" => short = true,
                "long" => longs += 1,
                "signed" | "__signed__" => signed = Some(true),
                "unsigned" => signed = Some(false),
                "struct" | "union" => {
                    self.at += 1;
                    spec.ty = Some(self.record_spec(word == "union", &mut spec)?);
                    seen = true;
                    continue;
                }
                "enum" => {
                    self.at += 1;
                    spec.ty = Some(self.enum_spec()?);
                    seen = true;
                    continue;
                }
                _ => {
                    let has_base = seen || base.is_some() || short || longs > 0 || signed.is_some();
                    if !has_base {
                        if let Some(ty) = self.typedefs.get(word).cloned() {
                            spec.ty = Some(ty);
                            seen = true;
                            self.at += 1;
                            continue;
                        }
                        let next_known = match self.tok_at(1) {
                            Some(Tok::Ident(next)) => is_type_word(next) || self.typedefs.contains_key(next) || spec_word(next),
                            _ => false,
                        };
                        if next_known {
                            self.at += 1;
                            continue;
                        }
                        if self.punct_at(1, "*") {
                            spec.ty = Some(CTy::Opaque(word.to_string()));
                            seen = true;
                            self.at += 1;
                            continue;
                        }
                        let declarator_follows = matches!(self.tok_at(1), Some(Tok::Ident(_)))
                            && ["(", ";", ",", "[", "=", ")", ":"].iter().any(|p| self.punct_at(2, p));
                        if declarator_follows {
                            spec.ty = Some(CTy::Opaque(word.to_string()));
                            seen = true;
                            self.at += 1;
                            continue;
                        }
                        if matches!(self.tok_at(1), Some(Tok::Ident(_))) {
                            self.at += 1;
                            continue;
                        }
                        break;
                    }
                    let skip = matches!(self.tok_at(1), Some(Tok::Ident(_))) && !self.typedefs.contains_key(word);
                    if skip {
                        self.at += 1;
                        continue;
                    }
                    break;
                }
            }
            self.at += 1;
        }
        if spec.ty.is_none() {
            let ty = match (base, longs, short, signed) {
                (Some("void"), ..) => Some(CTy::Void),
                (Some("bool"), ..) => Some(CTy::Bool),
                (Some("float"), ..) => Some(CTy::Float(4)),
                (Some("double"), 0, ..) => Some(CTy::Float(8)),
                (Some("double"), ..) => Some(CTy::LongDouble),
                (Some("int128"), ..) => Some(CTy::Opaque("__int128".into())),
                (Some("complex"), ..) => Some(CTy::Opaque("_Complex".into())),
                (Some("char"), _, _, None) => Some(CTy::Char),
                (Some("char"), _, _, Some(sign)) => Some(CTy::Int { bytes: 1, signed: sign }),
                (_, _, true, sign) => Some(CTy::Int { bytes: 2, signed: sign.unwrap_or(true) }),
                (_, 0, _, sign) if base.is_some() || sign.is_some() => Some(CTy::Int { bytes: 4, signed: sign.unwrap_or(true) }),
                (_, 1, _, sign) => Some(CTy::Int { bytes: long_bytes(), signed: sign.unwrap_or(true) }),
                (_, n, _, sign) if n >= 2 => Some(CTy::Int { bytes: 8, signed: sign.unwrap_or(true) }),
                _ => None,
            };
            spec.ty = ty;
        }
        if spec.ty.is_none() && !spec.typedef && !spec.extern_ && !spec.static_ && !spec.inline {
            return Err(format!("expected a type, found {}", self.describe()));
        }
        Ok(spec)
    }

    fn record_spec(&mut self, is_union: bool, spec: &mut Spec) -> Result<CTy, String> {
        spec.packed |= self.skip_trailing();
        let tag = match self.word().map(str::to_string) {
            Some(word) if !ATTRIBUTE_WORDS.contains(&word.as_str()) => {
                self.at += 1;
                Some(word)
            }
            _ => None,
        };
        spec.packed |= self.skip_trailing();
        let export = self.last_export;
        let position = self.at;
        let index = match tag.as_ref().and_then(|tag| self.tags.get(tag)) {
            Some(&index) => index,
            None => {
                self.model.records.push(Record { tag: tag.clone(), name: None, is_union, fields: None, pack: None, export });
                let index = self.model.records.len() - 1;
                if let Some(tag) = &tag {
                    self.tags.insert(tag.clone(), index);
                }
                index
            }
        };
        if !self.punct("{") {
            return Ok(CTy::Record(index));
        }
        self.at += 1;
        let mut fields = Vec::new();
        while !self.punct("}") {
            if self.eof() {
                return Err("unterminated struct".into());
            }
            if self.eat(";") {
                continue;
            }
            let member = self.specifiers()?;
            let base = member.ty.clone().ok_or("a struct member needs a type")?;
            if self.eat(";") {
                fields.push(Field { name: None, ty: base, bits: None });
                continue;
            }
            loop {
                if self.eat(":") {
                    let width = self.integer()?;
                    fields.push(Field { name: None, ty: base.clone(), bits: Some(width as u32) });
                } else {
                    let (name, ty) = self.declarator(base.clone(), member.is_const)?;
                    let bits = if self.eat(":") { Some(self.integer()? as u32) } else { None };
                    fields.push(Field { name, ty, bits });
                }
                self.skip_trailing();
                if self.eat(",") {
                    continue;
                }
                break;
            }
            self.expect(";")?;
        }
        self.at += 1;
        spec.packed |= self.skip_trailing();
        let pack = if spec.packed { Some(1) } else { self.pack_here(position) };
        let record = &mut self.model.records[index];
        record.fields = Some(fields);
        record.is_union = is_union;
        record.export |= export;
        record.pack = pack;
        Ok(CTy::Record(index))
    }

    fn enum_spec(&mut self) -> Result<CTy, String> {
        self.skip_trailing();
        let tag = match self.word().map(str::to_string) {
            Some(word) if !ATTRIBUTE_WORDS.contains(&word.as_str()) => {
                self.at += 1;
                Some(word)
            }
            _ => None,
        };
        if self.eat(":") {
            let _ = self.specifiers()?;
        }
        let existing = tag.as_ref().and_then(|tag| self.enum_tags.get(tag)).copied();
        if !self.punct("{") {
            return match existing {
                Some(index) => Ok(CTy::Enum(index)),
                None => {
                    self.model.enums.push(EnumDecl { tag: tag.clone(), repr: CTy::Int { bytes: 4, signed: true } });
                    let index = self.model.enums.len() - 1;
                    if let Some(tag) = tag {
                        self.enum_tags.insert(tag, index);
                    }
                    Ok(CTy::Enum(index))
                }
            };
        }
        self.at += 1;
        let export = self.last_export;
        let mut next = 0i128;
        let mut values = Vec::new();
        while !self.punct("}") {
            let name = match self.tok() {
                Some(Tok::Ident(name)) => name.clone(),
                _ => return Err(format!("expected an enumerator name, found {}", self.describe())),
            };
            self.at += 1;
            self.skip_trailing();
            if self.eat("=") {
                next = self.integer()?;
            }
            values.push(next);
            self.consts.insert(name.clone(), Num::Int(next));
            self.model.constants.push(Constant { name, value: Num::Int(next), export });
            next += 1;
            if !self.eat(",") {
                break;
            }
        }
        self.expect("}")?;
        let low = values.iter().copied().min().unwrap_or(0);
        let high = values.iter().copied().max().unwrap_or(0);
        let repr = if low >= i128::from(i32::MIN) && high <= i128::from(i32::MAX) {
            CTy::Int { bytes: 4, signed: true }
        } else if low >= 0 && high <= i128::from(u32::MAX) {
            CTy::Int { bytes: 4, signed: false }
        } else {
            CTy::Int { bytes: 8, signed: low < 0 }
        };
        let index = match existing {
            Some(index) => {
                self.model.enums[index].repr = repr;
                index
            }
            None => {
                self.model.enums.push(EnumDecl { tag: tag.clone(), repr });
                let index = self.model.enums.len() - 1;
                if let Some(tag) = tag {
                    self.enum_tags.insert(tag, index);
                }
                index
            }
        };
        Ok(CTy::Enum(index))
    }

    fn declarator(&mut self, base: CTy, base_const: bool) -> Result<(Option<String>, CTy), String> {
        let (name, mods) = self.declarator_mods()?;
        let mut ty = base;
        let mut pointee_const = base_const;
        for modifier in mods {
            match modifier {
                Mod::Ptr(quals) => {
                    ty = CTy::Ptr(Box::new(ty), pointee_const);
                    pointee_const = quals;
                }
                Mod::Array(count) => ty = CTy::Array(Box::new(ty), count),
                Mod::Func(params, variadic) => ty = CTy::Func(Box::new(FuncTy { ret: ty, params, variadic })),
            }
        }
        Ok((name, ty))
    }

    fn declarator_mods(&mut self) -> Result<(Option<String>, Vec<Mod>), String> {
        let mut pointers = Vec::new();
        loop {
            if self.eat("*") {
                let mut constant = false;
                loop {
                    match self.word() {
                        Some("const") => {
                            constant = true;
                            self.at += 1;
                        }
                        Some(word) if SKIPPED_WORDS.contains(&word) => self.at += 1,
                        Some(word) if ATTRIBUTE_WORDS.contains(&word) => {
                            self.skip_attribute();
                        }
                        _ => break,
                    }
                }
                pointers.push(Mod::Ptr(constant));
                continue;
            }
            let word = self.word().map(str::to_string);
            match word {
                Some(word) if SKIPPED_WORDS.contains(&word.as_str()) || word == "const" => self.at += 1,
                Some(word) if ATTRIBUTE_WORDS.contains(&word.as_str()) => {
                    self.skip_attribute();
                }
                Some(word)
                    if !self.typedefs.contains_key(&word)
                        && matches!(self.tok_at(1), Some(Tok::Ident(_)) | Some(Tok::Punct(_)))
                        && (matches!(self.tok_at(1), Some(Tok::Ident(_))) || self.punct_at(1, "*"))
                        && !is_type_word(&word) =>
                {
                    self.at += 1;
                }
                _ => break,
            }
        }
        let mut name = None;
        let mut nested = Vec::new();
        if self.punct("(") && self.looks_nested() {
            self.at += 1;
            let (inner_name, inner) = self.declarator_mods()?;
            name = inner_name;
            nested = inner;
            self.expect(")")?;
        } else if let Some(word) = self.word().map(str::to_string) {
            if !is_type_word(&word) {
                name = Some(word);
                self.at += 1;
            }
        }
        self.skip_trailing_attributes_only();
        let mut suffixes = Vec::new();
        loop {
            if self.eat("[") {
                while matches!(self.word(), Some("static" | "const" | "restrict" | "volatile")) {
                    self.at += 1;
                }
                if self.eat("]") {
                    suffixes.push(Mod::Array(None));
                } else {
                    let count = self.integer()?;
                    self.expect("]")?;
                    suffixes.push(Mod::Array(Some(count as u64)));
                }
            } else if self.punct("(") {
                self.at += 1;
                let (params, variadic) = self.parameters()?;
                suffixes.push(Mod::Func(params, variadic));
            } else {
                break;
            }
            self.skip_trailing_attributes_only();
        }
        let mut mods = pointers;
        mods.extend(suffixes.into_iter().rev());
        mods.extend(nested);
        Ok((name, mods))
    }

    fn skip_trailing_attributes_only(&mut self) {
        while matches!(self.word(), Some(word) if ATTRIBUTE_WORDS.contains(&word)) {
            self.skip_attribute();
        }
    }

    fn looks_nested(&self) -> bool {
        match self.tok_at(1) {
            Some(Tok::Punct(p)) => p == "*" || p == "(" || p == "^",
            Some(Tok::Ident(word)) => {
                !is_type_word(word) && !self.typedefs.contains_key(word) && !SKIPPED_WORDS.contains(&word.as_str()) && !spec_word(word) || matches!(self.tok_at(2), Some(Tok::Punct(p)) if p == "*")
            }
            _ => false,
        }
    }

    fn parameters(&mut self) -> Result<(Vec<Param>, bool), String> {
        let mut params = Vec::new();
        let mut variadic = false;
        if self.eat(")") {
            return Ok((params, false));
        }
        if self.word() == Some("void") && self.punct_at(1, ")") {
            self.at += 2;
            return Ok((params, false));
        }
        loop {
            if self.eat("...") {
                variadic = true;
            } else {
                let spec = self.specifiers()?;
                let base = spec.ty.clone().ok_or("a parameter needs a type")?;
                let (name, ty) = self.declarator(base, spec.is_const)?;
                let ty = match ty {
                    CTy::Array(element, _) => CTy::Ptr(element, false),
                    func @ CTy::Func(_) => CTy::Ptr(Box::new(func), false),
                    other => other,
                };
                params.push(Param { name, ty });
            }
            self.skip_trailing();
            if self.eat(",") {
                continue;
            }
            self.expect(")")?;
            return Ok((params, variadic));
        }
    }

    fn integer(&mut self) -> Result<i128, String> {
        match self.ternary()? {
            Num::Int(value) => Ok(value),
            Num::Float(_) | Num::Str(_) => Err("a whole-number constant is required".into()),
        }
    }

    fn ternary(&mut self) -> Result<Num, String> {
        let condition = self.binary(0)?;
        if self.eat("?") {
            let yes = self.ternary()?;
            self.expect(":")?;
            let no = self.ternary()?;
            return Ok(if condition.truthy() { yes } else { no });
        }
        Ok(condition)
    }

    fn binary(&mut self, minimum: u8) -> Result<Num, String> {
        let mut left = self.unary()?;
        loop {
            let Some(Tok::Punct(op)) = self.tok() else { break };
            let op = op.clone();
            let level = match op.as_str() {
                "||" => 1,
                "&&" => 2,
                "|" => 3,
                "^" => 4,
                "&" => 5,
                "==" | "!=" => 6,
                "<" | ">" | "<=" | ">=" => 7,
                "<<" | ">>" => 8,
                "+" | "-" => 9,
                "*" | "/" | "%" => 10,
                _ => break,
            };
            if level <= minimum {
                break;
            }
            self.at += 1;
            let right = self.binary(level)?;
            left = apply(&op, left, right)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Num, String> {
        if let Some(Tok::Punct(op)) = self.tok().cloned() {
            if matches!(op.as_str(), "-" | "+" | "!" | "~") {
                self.at += 1;
                let value = self.unary()?;
                return Ok(match (op.as_str(), value) {
                    ("-", Num::Int(v)) => Num::Int(-v),
                    ("-", Num::Float(v)) => Num::Float(-v),
                    ("+", v) => v,
                    ("!", v) => Num::Int(i128::from(!v.truthy())),
                    ("~", Num::Int(v)) => Num::Int(!v),
                    _ => return Err("bad operand".into()),
                });
            }
            if op == "(" && self.type_starts_at(1) {
                self.at += 1;
                let spec = self.specifiers()?;
                let base = spec.ty.ok_or("expected a type in a cast")?;
                let (_, ty) = self.declarator(base, false)?;
                self.expect(")")?;
                let value = self.unary()?;
                return Ok(match (&ty, value) {
                    (CTy::Int { bytes, signed }, Num::Int(v)) => Num::Int(wrap(v, *bytes, *signed)),
                    (CTy::Int { bytes, signed }, Num::Float(v)) => Num::Int(wrap(v as i128, *bytes, *signed)),
                    (CTy::Float(_), Num::Int(v)) => Num::Float(v as f64),
                    (CTy::Float(_), v) => v,
                    (_, v) => v,
                });
            }
        }
        if self.word() == Some("sizeof") {
            self.at += 1;
            let wrapped = self.eat("(");
            if !wrapped || !self.type_starts_at(0) {
                return Err("sizeof is only supported on type names".into());
            }
            let spec = self.specifiers()?;
            let base = spec.ty.ok_or("expected a type")?;
            let (_, ty) = self.declarator(base, false)?;
            self.expect(")")?;
            let (size, _) = self.model.layout(&ty)?;
            return Ok(Num::Int(i128::from(size)));
        }
        self.primary()
    }

    fn type_starts_at(&self, ahead: usize) -> bool {
        match self.tok_at(ahead) {
            Some(Tok::Ident(word)) => is_type_word(word) || self.typedefs.contains_key(word),
            _ => false,
        }
    }

    fn primary(&mut self) -> Result<Num, String> {
        match self.tok().cloned() {
            Some(Tok::Int(value)) | Some(Tok::Char(value)) => {
                self.at += 1;
                Ok(Num::Int(value))
            }
            Some(Tok::Float(value)) => {
                self.at += 1;
                Ok(Num::Float(value))
            }
            Some(Tok::Str(mut text)) => {
                self.at += 1;
                while let Some(Tok::Str(more)) = self.tok() {
                    text.push_str(more);
                    self.at += 1;
                }
                Ok(Num::Str(text))
            }
            Some(Tok::Ident(name)) => {
                self.at += 1;
                self.consts.get(&name).cloned().ok_or_else(|| format!("`{name}` is not a known constant"))
            }
            Some(Tok::Punct(open)) if open == "(" => {
                self.at += 1;
                let value = self.ternary()?;
                self.expect(")")?;
                Ok(value)
            }
            _ => Err(format!("expected a constant, found {}", self.describe())),
        }
    }
}

fn spec_word(word: &str) -> bool {
    SKIPPED_WORDS.contains(&word) || ATTRIBUTE_WORDS.contains(&word) || matches!(word, "static" | "extern" | "inline" | "typedef" | "const")
}

fn wrap(value: i128, bytes: u8, signed: bool) -> i128 {
    let bits = u32::from(bytes) * 8;
    let modulus = 1i128 << bits;
    let mut wrapped = value.rem_euclid(modulus);
    if signed && wrapped >= modulus / 2 {
        wrapped -= modulus;
    }
    wrapped
}

fn builtin_typedefs() -> HashMap<String, CTy> {
    let mut map = HashMap::new();
    let int = |bytes: u8, signed: bool| CTy::Int { bytes, signed };
    for (name, ty) in [
        ("int8_t", int(1, true)),
        ("uint8_t", int(1, false)),
        ("int16_t", int(2, true)),
        ("uint16_t", int(2, false)),
        ("int32_t", int(4, true)),
        ("uint32_t", int(4, false)),
        ("int64_t", int(8, true)),
        ("uint64_t", int(8, false)),
        ("intmax_t", int(8, true)),
        ("uintmax_t", int(8, false)),
        ("int_least8_t", int(1, true)),
        ("uint_least8_t", int(1, false)),
        ("int_least16_t", int(2, true)),
        ("uint_least16_t", int(2, false)),
        ("int_least32_t", int(4, true)),
        ("uint_least32_t", int(4, false)),
        ("int_least64_t", int(8, true)),
        ("uint_least64_t", int(8, false)),
        ("size_t", int(if cfg!(target_pointer_width = "64") { 8 } else { 4 }, false)),
        ("ssize_t", int(if cfg!(target_pointer_width = "64") { 8 } else { 4 }, true)),
        ("ptrdiff_t", int(if cfg!(target_pointer_width = "64") { 8 } else { 4 }, true)),
        ("intptr_t", int(if cfg!(target_pointer_width = "64") { 8 } else { 4 }, true)),
        ("uintptr_t", int(if cfg!(target_pointer_width = "64") { 8 } else { 4 }, false)),
        ("off_t", int(8, true)),
        ("time_t", int(8, true)),
        ("wchar_t", if cfg!(windows) { int(2, false) } else { int(4, true) }),
        ("char16_t", int(2, false)),
        ("char32_t", int(4, false)),
        ("bool", CTy::Bool),
        ("va_list", CTy::Opaque("va_list".into())),
    ] {
        map.insert(name.to_string(), ty);
    }
    map
}

pub fn run(output: Output) -> Result<Model, String> {
    let macros: HashMap<String, Vec<Tok>> = output.known.iter().cloned().collect();
    let order: Vec<String> = output.macros.iter().map(|(name, _)| name.clone()).collect();
    let mut parser = Parser {
        items: output.items,
        at: 0,
        pragmas: output.pragmas,
        model: Model::default(),
        typedefs: builtin_typedefs(),
        tags: HashMap::new(),
        enum_tags: HashMap::new(),
        consts: HashMap::new(),
        last_export: true,
    };
    parser.model.notes.extend(output.notes);
    parser.translation_unit();
    let mut skipped = 0usize;
    let known: Vec<String> = parser.model.constants.iter().map(|c| c.name.clone()).collect();
    for name in order {
        if name.starts_with('_') || known.contains(&name) {
            continue;
        }
        let body = expand_body(&macros, &macros[&name], 0);
        if body.is_empty() {
            continue;
        }
        let items: Vec<Item> = body.into_iter().map(|tok| Item { tok, file: 0, line: 0, export: true }).collect();
        let saved_items = std::mem::replace(&mut parser.items, items);
        let saved_at = std::mem::replace(&mut parser.at, 0);
        let value = parser.ternary();
        let complete = parser.eof();
        parser.items = saved_items;
        parser.at = saved_at;
        match value {
            Ok(value) if complete => {
                parser.consts.insert(name.clone(), value.clone());
                parser.model.constants.push(Constant { name, value, export: true });
            }
            _ => skipped += 1,
        }
    }
    if skipped > 0 {
        parser.model.notes.push(format!("{skipped} macro(s) are not constant expressions and were not exported"));
    }
    Ok(parser.model)
}
