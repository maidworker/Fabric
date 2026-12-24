use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DirId(pub u32);

impl DirId {
    pub fn index(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Read,
    Write,
    Append,
    ReadWrite,
}

#[derive(Clone)]
struct Root {
    path: PathBuf,
    write: bool,
}

#[derive(Default)]
pub struct Fs {
    dirs: Vec<Option<Root>>,
}

fn clean(relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty() {
        return Err("the path is empty; use \".\" for the directory itself".into());
    }
    if relative.contains('\0') {
        return Err("the path contains a NUL byte".into());
    }
    let unified = relative.replace('\\', "/");
    let mut cleaned = PathBuf::new();
    for component in Path::new(&unified).components() {
        match component {
            Component::Normal(part) => cleaned.push(part),
            Component::CurDir => {}
            Component::ParentDir => return Err(format!("`{relative}` uses `..`, which would leave the directory")),
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("`{relative}` is absolute; paths are relative to the directory handle"));
            }
        }
    }
    Ok(cleaned)
}

impl Fs {
    fn root(&self, dir: DirId, op: &str) -> Result<&Root, String> {
        self.dirs
            .get(dir.0 as usize)
            .and_then(Option::as_ref)
            .ok_or_else(|| format!("{op}: the directory handle is closed"))
    }

    fn writable(&self, dir: DirId, op: &str) -> Result<&Root, String> {
        let root = self.root(dir, op)?;
        if root.write {
            Ok(root)
        } else {
            Err(format!("{op}: this directory handle is read-only"))
        }
    }

    fn resolve(root: &Root, relative: &str, op: &str) -> Result<PathBuf, String> {
        let tail = clean(relative).map_err(|error| format!("{op}: {error}"))?;
        let target = root.path.join(tail);
        let mut probe = target.clone();
        loop {
            if fs::symlink_metadata(&probe).is_ok() {
                let real = fs::canonicalize(&probe)
                    .map_err(|error| format!("{op}: cannot resolve `{relative}`: {error}"))?;
                if !real.starts_with(&root.path) {
                    return Err(format!("{op}: `{relative}` resolves outside the directory"));
                }
                break;
            }
            if !probe.pop() {
                break;
            }
        }
        Ok(target)
    }

    fn push(&mut self, root: Root) -> DirId {
        self.dirs.push(Some(root));
        DirId((self.dirs.len() - 1) as u32)
    }

    pub fn open(&mut self, path: &str, write: bool, create: bool, base: &Path) -> Result<DirId, String> {
        if create && !write {
            return Err("fs::open: `->create:true` needs `->write:true`".into());
        }
        let given = PathBuf::from(path);
        let full = if given.is_absolute() { given } else { base.join(given) };
        if create {
            fs::create_dir_all(&full)
                .map_err(|error| format!("fs::open: cannot create {}: {error}", full.display()))?;
        }
        let canonical = fs::canonicalize(&full)
            .map_err(|error| format!("fs::open: cannot open {}: {error}", full.display()))?;
        if !canonical.is_dir() {
            return Err(format!("fs::open: {} is not a directory", full.display()));
        }
        Ok(self.push(Root { path: canonical, write }))
    }

    pub fn narrow(&mut self, dir: DirId, path: &str, write: bool) -> Result<DirId, String> {
        let parent = self.root(dir, "fs::narrow")?.clone();
        if write && !parent.write {
            return Err("fs::narrow: a read-only handle cannot be narrowed into a writable one".into());
        }
        let target = Self::resolve(&parent, path, "fs::narrow")?;
        let canonical = fs::canonicalize(&target)
            .map_err(|error| format!("fs::narrow: cannot open `{path}`: {error}"))?;
        if !canonical.is_dir() {
            return Err(format!("fs::narrow: `{path}` is not a directory"));
        }
        Ok(self.push(Root { path: canonical, write }))
    }

    pub fn close(&mut self, dir: DirId) -> Result<(), String> {
        self.root(dir, "fs::close")?;
        self.dirs[dir.0 as usize] = None;
        Ok(())
    }

    pub fn read(&self, dir: DirId, path: &str) -> Result<String, String> {
        let target = Self::resolve(self.root(dir, "fs::read")?, path, "fs::read")?;
        fs::read_to_string(&target).map_err(|error| format!("fs::read: cannot read `{path}`: {error}"))
    }

    pub fn write(&self, dir: DirId, path: &str, contents: &str) -> Result<(), String> {
        let target = Self::resolve(self.writable(dir, "fs::write")?, path, "fs::write")?;
        fs::write(&target, contents).map_err(|error| format!("fs::write: cannot write `{path}`: {error}"))
    }

    pub fn append(&self, dir: DirId, path: &str, contents: &str) -> Result<(), String> {
        use std::io::Write;
        let target = Self::resolve(self.writable(dir, "fs::append")?, path, "fs::append")?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&target)
            .map_err(|error| format!("fs::append: cannot open `{path}`: {error}"))?;
        file.write_all(contents.as_bytes())
            .map_err(|error| format!("fs::append: cannot append to `{path}`: {error}"))
    }

    pub fn exists(&self, dir: DirId, path: &str) -> Result<bool, String> {
        Ok(Self::resolve(self.root(dir, "fs::exists")?, path, "fs::exists")?.exists())
    }

    pub fn is_file(&self, dir: DirId, path: &str) -> Result<bool, String> {
        Ok(Self::resolve(self.root(dir, "fs::is_file")?, path, "fs::is_file")?.is_file())
    }

    pub fn is_dir(&self, dir: DirId, path: &str) -> Result<bool, String> {
        Ok(Self::resolve(self.root(dir, "fs::is_dir")?, path, "fs::is_dir")?.is_dir())
    }

    pub fn mkdir(&self, dir: DirId, path: &str) -> Result<(), String> {
        let target = Self::resolve(self.writable(dir, "fs::mkdir")?, path, "fs::mkdir")?;
        fs::create_dir_all(&target).map_err(|error| format!("fs::mkdir: cannot create `{path}`: {error}"))
    }

    pub fn list(&self, dir: DirId, path: &str) -> Result<String, String> {
        let target = Self::resolve(self.root(dir, "fs::list")?, path, "fs::list")?;
        let entries = fs::read_dir(&target).map_err(|error| format!("fs::list: cannot list `{path}`: {error}"))?;
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| format!("fs::list: {error}"))?;
            let mut name = entry.file_name().to_string_lossy().to_string();
            if entry.path().is_dir() {
                name.push('/');
            }
            names.push(name);
        }
        names.sort();
        Ok(names.join("\n"))
    }

    pub fn delete(&self, dir: DirId, path: &str) -> Result<(), String> {
        let root = self.writable(dir, "fs::delete")?;
        let target = Self::resolve(root, path, "fs::delete")?;
        if target == root.path {
            return Err("fs::delete: the directory handle itself cannot be deleted".into());
        }
        let metadata = fs::symlink_metadata(&target)
            .map_err(|error| format!("fs::delete: cannot access `{path}`: {error}"))?;
        let result = if metadata.is_dir() { fs::remove_dir(&target) } else { fs::remove_file(&target) };
        result.map_err(|error| format!("fs::delete: cannot remove `{path}`: {error}"))
    }

    pub fn copy(&self, dir: DirId, from: &str, to: &str) -> Result<(), String> {
        let root = self.writable(dir, "fs::copy")?;
        let source = Self::resolve(root, from, "fs::copy")?;
        let destination = Self::resolve(root, to, "fs::copy")?;
        fs::copy(&source, &destination)
            .map(|_| ())
            .map_err(|error| format!("fs::copy: cannot copy `{from}` to `{to}`: {error}"))
    }

    pub fn rename(&self, dir: DirId, from: &str, to: &str) -> Result<(), String> {
        let root = self.writable(dir, "fs::move")?;
        let source = Self::resolve(root, from, "fs::move")?;
        let destination = Self::resolve(root, to, "fs::move")?;
        fs::rename(&source, &destination)
            .map_err(|error| format!("fs::move: cannot move `{from}` to `{to}`: {error}"))
    }

    pub fn open_file(&self, dir: DirId, path: &str, mode: Mode) -> Result<fs::File, String> {
        let root = if mode == Mode::Read { self.root(dir, "fs::open_stream")? } else { self.writable(dir, "fs::open_stream")? };
        let target = Self::resolve(root, path, "fs::open_stream")?;
        let mut options = fs::OpenOptions::new();
        match mode {
            Mode::Read => options.read(true),
            Mode::Write => options.write(true).create(true).truncate(true),
            Mode::Append => options.append(true).create(true),
            Mode::ReadWrite => options.read(true).write(true).create(true),
        };
        options.open(&target).map_err(|error| format!("fs::open_stream: cannot open `{path}`: {error}"))
    }

    pub fn walk(&self, dir: DirId, path: &str) -> Result<String, String> {
        let root = self.root(dir, "fs::walk")?;
        let start = Self::resolve(root, path, "fs::walk")?;
        let metadata = fs::symlink_metadata(&start).map_err(|error| format!("fs::walk: cannot access `{path}`: {error}"))?;
        if !metadata.is_dir() {
            return Err(format!("fs::walk: `{path}` is not a directory"));
        }
        let mut found = Vec::new();
        let mut pending = vec![(start.clone(), String::new())];
        while let Some((directory, prefix)) = pending.pop() {
            let entries = fs::read_dir(&directory).map_err(|error| format!("fs::walk: cannot list `{}`: {error}", directory.display()))?;
            for entry in entries {
                let entry = entry.map_err(|error| format!("fs::walk: {error}"))?;
                let name = entry.file_name().to_string_lossy().to_string();
                let kind = entry.file_type().map_err(|error| format!("fs::walk: {error}"))?;
                if kind.is_dir() {
                    found.push(format!("{prefix}{name}/"));
                    pending.push((entry.path(), format!("{prefix}{name}/")));
                } else {
                    found.push(format!("{prefix}{name}"));
                }
            }
        }
        found.sort();
        Ok(found.join("\n"))
    }

    pub fn size(&self, dir: DirId, path: &str) -> Result<u64, String> {
        let target = Self::resolve(self.root(dir, "fs::size")?, path, "fs::size")?;
        fs::metadata(&target).map(|m| m.len()).map_err(|error| format!("fs::size: cannot access `{path}`: {error}"))
    }

    pub fn modified(&self, dir: DirId, path: &str) -> Result<f64, String> {
        let target = Self::resolve(self.root(dir, "fs::modified")?, path, "fs::modified")?;
        let time = fs::metadata(&target)
            .and_then(|m| m.modified())
            .map_err(|error| format!("fs::modified: cannot access `{path}`: {error}"))?;
        Ok(match time.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_secs_f64(),
            Err(e) => -e.duration().as_secs_f64(),
        })
    }
}
