mod emit;
mod parse;
mod pre;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use emit::generate;
pub use pre::Num;

#[derive(Clone, Debug, PartialEq)]
pub enum CTy {
    Void,
    Bool,
    Char,
    Int { bytes: u8, signed: bool },
    Float(u8),
    LongDouble,
    Ptr(Box<CTy>, bool),
    Func(Box<FuncTy>),
    Array(Box<CTy>, Option<u64>),
    Record(usize),
    Enum(usize),
    Opaque(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: Option<String>,
    pub ty: CTy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FuncTy {
    pub ret: CTy,
    pub params: Vec<Param>,
    pub variadic: bool,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: Option<String>,
    pub ty: CTy,
    pub bits: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub tag: Option<String>,
    pub name: Option<String>,
    pub is_union: bool,
    pub fields: Option<Vec<Field>>,
    pub pack: Option<u32>,
    pub export: bool,
}

#[derive(Clone, Debug)]
pub struct EnumDecl {
    pub tag: Option<String>,
    pub repr: CTy,
}

#[derive(Clone, Debug)]
pub struct Constant {
    pub name: String,
    pub value: Num,
    pub export: bool,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub ty: FuncTy,
}

#[derive(Clone, Debug)]
pub struct Variable {
    pub name: String,
    pub ty: CTy,
    pub constant: bool,
}

#[derive(Default)]
pub struct Model {
    pub records: Vec<Record>,
    pub enums: Vec<EnumDecl>,
    pub constants: Vec<Constant>,
    pub functions: Vec<Function>,
    pub variables: Vec<Variable>,
    pub notes: Vec<String>,
    pub files: Vec<PathBuf>,
}

#[derive(Default, Clone)]
pub struct Options {
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct FieldLayout {
    pub name: String,
    pub ty: CTy,
    pub offset: u64,
    pub bits: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub struct RecordLayout {
    pub size: u64,
    pub align: u64,
    pub fields: Vec<FieldLayout>,
}

pub fn long_bytes() -> u8 {
    if cfg!(windows) { 4 } else { 8 }
}

pub fn import(path: &Path, options: &Options) -> Result<Model, String> {
    let output = pre::run(
        path,
        &pre::Options {
            includes: options.includes.clone(),
            system_includes: options.system_includes.clone(),
            defines: options.defines.clone(),
        },
    )?;
    let files = output.files.clone();
    let mut model = parse::run(output)?;
    model.files = files;
    Ok(model)
}

impl Model {
    pub fn layout(&self, ty: &CTy) -> Result<(u64, u64), String> {
        self.layout_in(ty, &mut Vec::new())
    }

    fn layout_in(&self, ty: &CTy, active: &mut Vec<usize>) -> Result<(u64, u64), String> {
        Ok(match ty {
            CTy::Void | CTy::Func(_) => return Err("has no size".into()),
            CTy::Bool | CTy::Char => (1, 1),
            CTy::Int { bytes, .. } => (u64::from(*bytes), u64::from(*bytes)),
            CTy::Float(bytes) => (u64::from(*bytes), u64::from(*bytes)),
            CTy::LongDouble => (16, 16),
            CTy::Ptr(..) => (8, 8),
            CTy::Enum(index) => self.layout_in(&self.enums[*index].repr, active)?,
            CTy::Opaque(name) => return Err(format!("`{name}` is an incomplete type")),
            CTy::Array(element, count) => {
                let (size, align) = self.layout_in(element, active)?;
                let count = count.ok_or("an array without a length has no size")?;
                (size.checked_mul(count).ok_or("array is too large")?, align)
            }
            CTy::Record(index) => {
                let layout = self.record_layout_in(*index, active)?;
                (layout.size, layout.align)
            }
        })
    }

    pub fn record_layout(&self, index: usize) -> Result<RecordLayout, String> {
        self.record_layout_in(index, &mut Vec::new())
    }

    fn record_layout_in(&self, index: usize, active: &mut Vec<usize>) -> Result<RecordLayout, String> {
        if active.contains(&index) {
            return Err("a struct contains itself".into());
        }
        let record = &self.records[index];
        let fields = record.fields.as_ref().ok_or_else(|| {
            format!("`{}` is an incomplete type", record.name.as_deref().or(record.tag.as_deref()).unwrap_or("struct"))
        })?;
        active.push(index);
        let result = self.place(record, fields, active);
        active.pop();
        result
    }

    fn place(&self, record: &Record, fields: &[Field], active: &mut Vec<usize>) -> Result<RecordLayout, String> {
        let pack = record.pack.map(u64::from);
        let mut placed = Vec::new();
        let mut align_all = 1u64;
        let mut cursor_bits = 0u64;
        let mut union_size = 0u64;
        for field in fields {
            let (size, natural) = self.layout_in(&field.ty, active)?;
            let align = pack.map_or(natural, |limit| natural.min(limit));
            if let Some(width) = field.bits {
                let unit = size * 8;
                if width == 0 {
                    if !record.is_union {
                        cursor_bits = cursor_bits.div_ceil(unit.max(1)) * unit.max(1);
                    }
                    continue;
                }
                if record.is_union {
                    union_size = union_size.max(size);
                    if let Some(name) = &field.name {
                        placed.push(FieldLayout { name: name.clone(), ty: field.ty.clone(), offset: 0, bits: Some((0, width)) });
                    }
                    align_all = align_all.max(align);
                    continue;
                }
                if pack.is_none() && cursor_bits / unit != (cursor_bits + u64::from(width) - 1) / unit {
                    cursor_bits = cursor_bits.div_ceil(unit) * unit;
                }
                if let Some(name) = &field.name {
                    let storage = cursor_bits / unit * size;
                    placed.push(FieldLayout {
                        name: name.clone(),
                        ty: field.ty.clone(),
                        offset: storage,
                        bits: Some(((cursor_bits - storage * 8) as u32, width)),
                    });
                    if pack.is_none() {
                        align_all = align_all.max(align);
                    }
                }
                cursor_bits += u64::from(width);
                continue;
            }
            let offset = if record.is_union {
                union_size = union_size.max(size);
                0
            } else {
                let start = cursor_bits.div_ceil(8).div_ceil(align) * align;
                cursor_bits = (start + size) * 8;
                start
            };
            align_all = align_all.max(align);
            match (&field.name, &field.ty) {
                (Some(name), ty) => placed.push(FieldLayout { name: name.clone(), ty: ty.clone(), offset, bits: None }),
                (None, CTy::Record(inner)) => {
                    let layout = self.record_layout_in(*inner, active)?;
                    for member in layout.fields {
                        placed.push(FieldLayout { offset: member.offset + offset, ..member });
                    }
                }
                (None, _) => {}
            }
        }
        let used = if record.is_union { union_size } else { cursor_bits.div_ceil(8) };
        let size = used.div_ceil(align_all) * align_all;
        Ok(RecordLayout { size, align: align_all, fields: placed })
    }

    pub fn has_bitfields(&self, index: usize) -> bool {
        self.records[index].fields.as_ref().is_some_and(|fields| {
            fields.iter().any(|field| field.bits.is_some() || matches!(&field.ty, CTy::Record(inner) if *inner != index && self.has_bitfields(*inner)))
        })
    }

    pub fn names(&self) -> HashMap<String, usize> {
        let mut names = HashMap::new();
        for (index, record) in self.records.iter().enumerate() {
            if let Some(name) = record.name.as_ref().or(record.tag.as_ref()) {
                names.entry(name.clone()).or_insert(index);
            }
        }
        names
    }
}

pub fn bind_command(args: &[String]) -> Result<i32, String> {
    let mut header = None;
    let mut options = Options::default();
    let mut name = None;
    let mut library = None;
    let mut output = None;
    let mut verbose = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = |what: &str| iter.next().cloned().ok_or_else(|| format!("{arg} needs {what}"));
        match arg.as_str() {
            "-I" => options.includes.push(PathBuf::from(value("a directory")?)),
            "-isystem" => options.system_includes.push(PathBuf::from(value("a directory")?)),
            "-D" => options.defines.push(crate::project::split_define(&value("NAME or NAME=VALUE")?)),
            "--name" => name = Some(value("a namespace")?),
            "--library" => library = Some(value("a library name")?),
            "-o" | "--out" => output = Some(PathBuf::from(value("a file")?)),
            "-v" | "--verbose" => verbose = true,
            other if other.starts_with("-I") && other.len() > 2 => options.includes.push(PathBuf::from(&other[2..])),
            other if other.starts_with("-D") && other.len() > 2 => options.defines.push(crate::project::split_define(&other[2..])),
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if header.replace(PathBuf::from(other)).is_some() {
                    return Err("only one header can be given; include the others from it".into());
                }
            }
        }
    }
    let header = header.ok_or("usage: fabric bind HEADER [-I DIR] [-isystem DIR] [-D NAME[=VALUE]] [--name NAME] [--library LIB] [-o FILE] [-v]")?;
    let name = name.unwrap_or_else(|| {
        let stem = header.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        if clean.is_empty() || clean.starts_with(|c: char| c.is_ascii_digit()) { format!("c_{clean}") } else { clean }
    });
    let model = import(&header, &options)?;
    let (text, notes) = generate(&model, &name, library.as_deref(), &header.display().to_string());
    match output {
        Some(path) => std::fs::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?,
        None => print!("{text}"),
    }
    if verbose {
        for note in &notes {
            eprintln!("note: {note}");
        }
    } else if let Some(last) = notes.last() {
        eprintln!("{last}; {} note(s), use -v to list", notes.len() - 1);
    }
    Ok(0)
}
