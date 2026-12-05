// custom compiler - trademarked by wudk

use std::path::{Path, PathBuf};

use crate::types::Ty;
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Native(pub u8);

pub struct NativeSig {
    pub name: &'static str,
    pub params: &'static [Ty],
    pub ret: Ty,
}

pub const NATIVES: &[NativeSig] = &[
    NativeSig { name: "fs::read", params: &[Ty::Str], ret: Ty::Str },
    NativeSig { name: "fs::write", params: &[Ty::Str, Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::append", params: &[Ty::Str, Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::exists", params: &[Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::is_file", params: &[Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::is_dir", params: &[Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::mkdir", params: &[Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::list", params: &[Ty::Str], ret: Ty::Str },
    NativeSig { name: "fs::delete", params: &[Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::copy", params: &[Ty::Str, Ty::Str], ret: Ty::Bool },
    NativeSig { name: "fs::move", params: &[Ty::Str, Ty::Str], ret: Ty::Bool },
];

pub const RESERVED_NAMESPACES: &[&str] = &["fs"];

impl Native {
    pub fn lookup(name: &str) -> Option<Native> {
        NATIVES
            .iter()
            .position(|sig| sig.name == name)
            .map(|index| Native(index as u8))
    }

    pub fn from_tag(tag: u8) -> Option<Native> {
        ((tag as usize) < NATIVES.len()).then_some(Native(tag))
    }

    pub fn sig(self) -> &'static NativeSig {
        &NATIVES[self.0 as usize]
    }

    pub fn name(self) -> &'static str {
        self.sig().name
    }

    pub fn arity(self) -> usize {
        self.sig().params.len()
    }
}

fn text(args: &[Value], index: usize, name: &str) -> Result<String, String> {
    match args.get(index) {
        Some(Value::Text(text)) => Ok(text.to_string()),
        Some(other) => Err(format!(
            "{name}: argument {} must be a string, got {}",
            index + 1,
            other.ty()
        )),
        None => Err(format!("{name}: missing argument {}", index + 1)),
    }
}

fn path(args: &[Value], index: usize, name: &str, base: &Path) -> Result<PathBuf, String> {
    let given = PathBuf::from(text(args, index, name)?);
    Ok(if given.is_absolute() { given } else { base.join(given) })
}

pub fn call(native: Native, args: Vec<Value>, base: &Path) -> Result<Value, String> {
    let name = native.name();
    if args.len() != native.arity() {
        return Err(format!(
            "{name} takes {} argument(s), got {}",
            native.arity(),
            args.len()
        ));
    }
    let first = path(&args, 0, name, base)?;

    match name {
        "fs::read" => std::fs::read_to_string(&first)
            .map(|contents| Value::Text(contents.into()))
            .map_err(|e| format!("{name}: cannot read {}: {e}", first.display())),
        "fs::write" => {
            let contents = text(&args, 1, name)?;
            std::fs::write(&first, contents)
                .map_err(|e| format!("{name}: cannot write {}: {e}", first.display()))?;
            Ok(Value::Bool(true))
        }
        "fs::append" => {
            use std::io::Write;
            let contents = text(&args, 1, name)?;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&first)
                .map_err(|e| format!("{name}: cannot open {}: {e}", first.display()))?;
            file.write_all(contents.as_bytes())
                .map_err(|e| format!("{name}: cannot append to {}: {e}", first.display()))?;
            Ok(Value::Bool(true))
        }
        "fs::exists" => Ok(Value::Bool(first.exists())),
        "fs::is_file" => Ok(Value::Bool(first.is_file())),
        "fs::is_dir" => Ok(Value::Bool(first.is_dir())),
        "fs::mkdir" => {
            std::fs::create_dir_all(&first)
                .map_err(|e| format!("{name}: cannot create {}: {e}", first.display()))?;
            Ok(Value::Bool(true))
        }
        "fs::list" => {
            let entries = std::fs::read_dir(&first)
                .map_err(|e| format!("{name}: cannot list {}: {e}", first.display()))?;
            let mut names = Vec::new();
            for entry in entries {
                let entry = entry.map_err(|e| format!("{name}: {e}"))?;
                let mut item = entry.file_name().to_string_lossy().to_string();
                if entry.path().is_dir() {
                    item.push('/');
                }
                names.push(item);
            }
            names.sort();
            Ok(Value::Text(names.join("\n").into()))
        }
        "fs::copy" => {
            let destination = path(&args, 1, name, base)?;
            std::fs::copy(&first, &destination).map_err(|e| {
                format!(
                    "{name}: cannot copy {} to {}: {e}",
                    first.display(),
                    destination.display()
                )
            })?;
            Ok(Value::Bool(true))
        }
        "fs::move" => {
            let destination = path(&args, 1, name, base)?;
            std::fs::rename(&first, &destination).map_err(|e| {
                format!(
                    "{name}: cannot move {} to {}: {e}",
                    first.display(),
                    destination.display()
                )
            })?;
            Ok(Value::Bool(true))
        }
        "fs::delete" => {
            let metadata = std::fs::metadata(&first)
                .map_err(|e| format!("{name}: cannot access {}: {e}", first.display()))?;
            if metadata.is_dir() {
                std::fs::remove_dir(&first).map_err(|e| {
                    format!("{name}: cannot remove directory {}: {e}", first.display())
                })?;
            } else {
                std::fs::remove_file(&first)
                    .map_err(|e| format!("{name}: cannot remove file {}: {e}", first.display()))?;
            }
            Ok(Value::Bool(true))
        }
        _ => Err(format!("unknown native function '{name}'")),
    }
}
