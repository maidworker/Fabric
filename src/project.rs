// custom compiler - trademarked by wudk

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::driver::Source;

#[derive(Clone, Debug, PartialEq)]
pub enum DepSource {
    Path(String),
    Git(String),
    Archive(String),
    Version(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dependency {
    pub name: String,
    pub source: DepSource,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Binding {
    pub name: String,
    pub header: String,
    pub include: Vec<String>,
    pub system: Vec<String>,
    pub define: Vec<String>,
    pub library: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: Option<String>,
    pub entry: String,
    pub description: Option<String>,
    pub license: Option<String>,
    pub authors: Vec<String>,
    pub dependencies: Vec<Dependency>,
    pub bindings: Vec<Binding>,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn valid_version(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && (p.len() == 1 || !p.starts_with('0')))
        && pre.is_none_or(|p| {
            !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
        })
}

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Str(String),
    Arr(Vec<Val>),
    Table(Vec<(String, Val)>),
    Raw(String),
}

fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (index, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..index],
            _ => {}
        }
    }
    line
}

fn parse_value(text: &str) -> Result<(Val, &str), String> {
    let text = text.trim_start();
    if let Some(rest) = text.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((index, c)) = chars.next() {
            match c {
                '"' => return Ok((Val::Str(out), &rest[index + 1..])),
                '\\' => match chars.next() {
                    Some((_, 'n')) => out.push('\n'),
                    Some((_, 't')) => out.push('\t'),
                    Some((_, other)) => out.push(other),
                    None => break,
                },
                other => out.push(other),
            }
        }
        return Err("unterminated string".into());
    }
    if let Some(mut rest) = text.strip_prefix('[') {
        let mut items = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(']') {
                return Ok((Val::Arr(items), after));
            }
            let (value, after) = parse_value(rest)?;
            items.push(value);
            rest = after.trim_start();
            if let Some(after) = rest.strip_prefix(',') {
                rest = after;
            } else if !rest.starts_with(']') {
                return Err("expected `,` or `]` in array".into());
            }
        }
    }
    if let Some(mut rest) = text.strip_prefix('{') {
        let mut fields = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix('}') {
                return Ok((Val::Table(fields), after));
            }
            let (key, after) = rest
                .split_once('=')
                .ok_or_else(|| "expected `key = value` in table".to_string())?;
            let (value, after) = parse_value(after)?;
            fields.push((key.trim().trim_matches('"').to_string(), value));
            rest = after.trim_start();
            if let Some(after) = rest.strip_prefix(',') {
                rest = after;
            } else if !rest.starts_with('}') {
                return Err("expected `,` or `}` in table".into());
            }
        }
    }
    let end = text.find([',', '}', ']']).unwrap_or(text.len());
    let raw = text[..end].trim();
    if raw.is_empty() {
        return Err("missing value".into());
    }
    Ok((Val::Raw(raw.to_string()), &text[end..]))
}

fn parse_toml(text: &str) -> Result<Vec<(String, Vec<(String, Val)>)>, String> {
    let mut sections: Vec<(String, Vec<(String, Val)>)> = vec![(String::new(), Vec::new())];
    for (number, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")) {
            sections.push((format!("[[{}]]", header.trim()), Vec::new()));
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sections.push((header.trim().to_string(), Vec::new()));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `key = value`", number + 1));
        };
        let (value, rest) = parse_value(value).map_err(|e| format!("line {}: {e}", number + 1))?;
        if !rest.trim().is_empty() {
            return Err(format!("line {}: unexpected `{}` after value", number + 1, rest.trim()));
        }
        sections
            .last_mut()
            .unwrap()
            .1
            .push((key.trim().trim_matches('"').to_string(), value));
    }
    Ok(sections)
}

fn as_string(value: &Val) -> Option<String> {
    match value {
        Val::Str(text) | Val::Raw(text) => Some(text.clone()),
        _ => None,
    }
}

pub fn parse_manifest(text: &str, fallback_name: &str) -> Result<Manifest, String> {
    let sections = parse_toml(text)?;
    let mut manifest = Manifest {
        name: fallback_name.to_string(),
        version: None,
        entry: "src/main.f".to_string(),
        description: None,
        license: None,
        authors: Vec::new(),
        dependencies: Vec::new(),
        bindings: Vec::new(),
    };
    for (section, fields) in &sections {
        match section.as_str() {
            "" | "package" => {
                for (key, value) in fields {
                    match key.as_str() {
                        "name" => manifest.name = as_string(value).ok_or("`name` must be a string")?,
                        "version" => manifest.version = Some(as_string(value).ok_or("`version` must be a string")?),
                        "entry" => manifest.entry = as_string(value).ok_or("`entry` must be a string")?,
                        "description" => manifest.description = as_string(value),
                        "license" => manifest.license = as_string(value),
                        "authors" => {
                            if let Val::Arr(items) = value {
                                manifest.authors = items.iter().filter_map(as_string).collect();
                            }
                        }
                        _ => {}
                    }
                }
            }
            "dependencies" => {
                for (name, value) in fields {
                    if !valid_name(name) {
                        return Err(format!("invalid dependency name `{name}`"));
                    }
                    let source = match value {
                        Val::Table(entries) => {
                            let find = |key: &str| {
                                entries
                                    .iter()
                                    .find(|(k, _)| k == key)
                                    .and_then(|(_, v)| as_string(v))
                            };
                            if let Some(path) = find("path") {
                                DepSource::Path(path)
                            } else if let Some(git) = find("git") {
                                DepSource::Git(git)
                            } else if let Some(archive) = find("archive") {
                                DepSource::Archive(archive)
                            } else if let Some(version) = find("version") {
                                DepSource::Version(version)
                            } else {
                                return Err(format!("dependency `{name}` needs `path`, `git`, `archive`, or `version`"));
                            }
                        }
                        other => {
                            let text = as_string(other).ok_or_else(|| format!("dependency `{name}` is malformed"))?;
                            if text.starts_with("https://")
                                || text.starts_with("http://")
                                || text.starts_with("git@")
                                || text.starts_with("file://")
                            {
                                DepSource::Git(text)
                            } else {
                                DepSource::Version(text)
                            }
                        }
                    };
                    manifest.dependencies.push(Dependency {
                        name: name.clone(),
                        source,
                    });
                }
            }
            "bindings" => {
                for (name, value) in fields {
                    if !valid_name(name) || name.contains('-') || crate::natives::RESERVED_NAMESPACES.contains(&name.as_str()) {
                        return Err(format!("`{name}` cannot be used as a binding namespace"));
                    }
                    let Val::Table(entries) = value else {
                        return Err(format!("binding `{name}` must be a table such as {{ header = \"lib.h\" }}"));
                    };
                    let find = |key: &str| entries.iter().find(|(k, _)| k == key).map(|(_, v)| v);
                    let list = |key: &str| -> Vec<String> {
                        match find(key) {
                            Some(Val::Arr(items)) => items.iter().filter_map(as_string).collect(),
                            Some(other) => as_string(other).into_iter().collect(),
                            None => Vec::new(),
                        }
                    };
                    let header = find("header").and_then(as_string).ok_or_else(|| format!("binding `{name}` needs a `header`"))?;
                    manifest.bindings.push(Binding {
                        name: name.clone(),
                        header,
                        include: list("include"),
                        system: list("system"),
                        define: list("define"),
                        library: find("library").and_then(as_string),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(manifest)
}

pub fn find_root(start: &Path) -> Option<PathBuf> {
    let start = if start.is_absolute() {
        start.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(start)
    };
    start
        .ancestors()
        .find(|dir| dir.join("Fabric.toml").is_file())
        .map(Path::to_path_buf)
}

pub fn load_project(root: &Path) -> Result<Project, String> {
    let path = root.join("Fabric.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let fallback = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "project".to_string());
    let manifest = parse_manifest(&text, &fallback).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Project {
        root: root.to_path_buf(),
        manifest,
    })
}

impl Project {
    pub fn entry_path(&self) -> PathBuf {
        self.root.join(&self.manifest.entry)
    }

    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !valid_name(&self.manifest.name) {
            problems.push(format!(
                "package name `{}` may contain only letters, numbers, `_` and `-`",
                self.manifest.name
            ));
        }
        match &self.manifest.version {
            None => problems.push("Fabric.toml has no `version`".to_string()),
            Some(version) if !valid_version(version) => {
                problems.push(format!("version `{version}` is not of the form MAJOR.MINOR.PATCH"))
            }
            _ => {}
        }
        if !self.entry_path().is_file() {
            problems.push(format!("entry file `{}` does not exist", self.manifest.entry));
        }
        let entry = Path::new(&self.manifest.entry);
        if entry.is_absolute() || entry.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            problems.push("entry must be a relative path inside the project".to_string());
        }
        problems
    }
}

pub fn installed_packages(root: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join("packages")) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    names.sort();
    names
}

pub fn package_dependencies(root: &Path, name: &str) -> Vec<String> {
    let manifest = root.join("packages").join(name).join("Fabric.toml");
    fs::read_to_string(manifest)
        .ok()
        .and_then(|text| parse_manifest(&text, name).ok())
        .map(|m| m.dependencies.into_iter().map(|d| d.name).collect())
        .unwrap_or_default()
}

pub fn package_requirements(root: &Path, name: &str) -> Vec<Dependency> {
    let manifest = root.join("packages").join(name).join("Fabric.toml");
    fs::read_to_string(manifest)
        .ok()
        .and_then(|text| parse_manifest(&text, name).ok())
        .map(|m| m.dependencies)
        .unwrap_or_default()
}

pub fn package_order(root: &Path) -> Result<Vec<String>, String> {
    let installed = installed_packages(root);
    let installed_set: BTreeSet<&str> = installed.iter().map(String::as_str).collect();
    let graph: BTreeMap<&str, Vec<String>> = installed
        .iter()
        .map(|name| {
            let deps = package_dependencies(root, name)
                .into_iter()
                .filter(|d| installed_set.contains(d.as_str()))
                .collect();
            (name.as_str(), deps)
        })
        .collect();

    let mut order: Vec<String> = Vec::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    let mut active: Vec<String> = Vec::new();

    fn visit(
        name: &str,
        graph: &BTreeMap<&str, Vec<String>>,
        done: &mut BTreeSet<String>,
        active: &mut Vec<String>,
        order: &mut Vec<String>,
    ) -> Result<(), String> {
        if done.contains(name) {
            return Ok(());
        }
        if let Some(position) = active.iter().position(|n| n == name) {
            let mut cycle: Vec<String> = active[position..].to_vec();
            cycle.push(name.to_string());
            return Err(format!("dependency cycle: {}", cycle.join(" -> ")));
        }
        active.push(name.to_string());
        let mut deps = graph.get(name).cloned().unwrap_or_default();
        deps.sort();
        for dep in deps {
            visit(&dep, graph, done, active, order)?;
        }
        active.pop();
        done.insert(name.to_string());
        order.push(name.to_string());
        Ok(())
    }

    for name in graph.keys() {
        visit(name, &graph, &mut done, &mut active, &mut order)?;
    }
    Ok(order)
}

pub fn execution_root(entry: &Path) -> PathBuf {
    let parent = entry.parent().unwrap_or(Path::new(""));
    let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
    find_root(parent).unwrap_or_else(|| parent.to_path_buf())
}

pub fn binding_source(base: &Path, binding: &Binding) -> Result<Source, String> {
    let options = crate::cheader::Options {
        includes: binding.include.iter().map(|dir| base.join(dir)).collect(),
        system_includes: binding.system.iter().map(|dir| base.join(dir)).collect(),
        defines: binding.define.iter().map(|item| split_define(item)).collect(),
    };
    let header = base.join(&binding.header);
    let model = crate::cheader::import(&header, &options).map_err(|e| format!("binding `{}`: {e}", binding.name))?;
    let (text, _) = crate::cheader::generate(&model, &binding.name, binding.library.as_deref(), &binding.header);
    Ok(Source::new(format!("bindings/{}.f", binding.name), text))
}

pub fn split_define(item: &str) -> (String, String) {
    match item.split_once('=') {
        Some((name, value)) => (name.trim().to_string(), value.trim().to_string()),
        None => (item.trim().to_string(), String::new()),
    }
}

fn project_bindings(dir: &Path, name: &str, sources: &mut Vec<Source>) -> Result<(), String> {
    let manifest = dir.join("Fabric.toml");
    let Ok(text) = fs::read_to_string(&manifest) else { return Ok(()) };
    let parsed = parse_manifest(&text, name).map_err(|e| format!("{}: {e}", manifest.display()))?;
    for binding in &parsed.bindings {
        sources.push(binding_source(dir, binding)?);
    }
    Ok(())
}

pub fn collect_sources(entry: &Path, entry_text: &str) -> Result<Vec<Source>, String> {
    let root = execution_root(entry);
    let mut sources = Vec::new();
    if root.join("packages").is_dir() {
        for name in package_order(&root)? {
            project_bindings(&root.join("packages").join(&name), &name, &mut sources)?;
        }
    }
    project_bindings(&root, "project", &mut sources)?;
    if root.join("packages").is_dir() {
        for name in package_order(&root)? {
            let module = root.join("packages").join(&name).join("src").join("lib.f");
            if module.is_file() {
                let text = fs::read_to_string(&module)
                    .map_err(|e| format!("cannot read package module {}: {e}", module.display()))?;
                sources.push(Source::new(format!("packages/{name}/src/lib.f"), text));
            }
        }
    }
    sources.push(Source::new(entry.display().to_string(), entry_text));
    Ok(sources)
}

#[derive(Clone, Debug, PartialEq)]
pub struct LockEntry {
    pub name: String,
    pub version: Option<String>,
    pub source: String,
    pub checksum: Option<String>,
    pub dependencies: Vec<String>,
}

pub fn read_lock(root: &Path) -> Result<Vec<LockEntry>, String> {
    let path = root.join("Fabric.lock");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("cannot read Fabric.lock: {e}"))?;
    let mut entries = Vec::new();
    for (section, fields) in parse_toml(&text).map_err(|e| format!("Fabric.lock: {e}"))? {
        if section != "[[package]]" {
            continue;
        }
        let get = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .and_then(|(_, v)| as_string(v))
        };
        let name = get("name").ok_or("Fabric.lock: package entry has no name")?;
        entries.push(LockEntry {
            name,
            version: get("version"),
            source: get("source").unwrap_or_default(),
            checksum: get("checksum"),
            dependencies: fields
                .iter()
                .find(|(k, _)| k == "dependencies")
                .map(|(_, v)| match v {
                    Val::Arr(items) => items.iter().filter_map(as_string).collect(),
                    _ => Vec::new(),
                })
                .unwrap_or_default(),
        });
    }
    Ok(entries)
}

pub fn write_lock(root: &Path, entries: &[LockEntry]) -> Result<(), String> {
    let mut sorted: Vec<&LockEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut text = String::from("# Generated by fpm. Do not edit manually.\n");
    for entry in sorted {
        text.push_str(&format!("\n[[package]]\nname = \"{}\"\n", entry.name));
        if let Some(version) = &entry.version {
            text.push_str(&format!("version = \"{version}\"\n"));
        }
        text.push_str(&format!("source = \"{}\"\n", entry.source));
        if let Some(checksum) = &entry.checksum {
            text.push_str(&format!("checksum = \"{checksum}\"\n"));
        }
        if !entry.dependencies.is_empty() {
            let items: Vec<String> = entry.dependencies.iter().map(|item| format!("\"{item}\"")).collect();
            text.push_str(&format!("dependencies = [{}]\n", items.join(", ")));
        }
    }
    fs::write(root.join("Fabric.lock"), text).map_err(|e| format!("cannot write Fabric.lock: {e}"))
}
