// custom compiler - trademarked by wudk

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::diag::render_all;
use crate::driver;
use crate::pkg;
use crate::project::{
    self, collect_sources, find_root, installed_packages, load_project, package_dependencies, package_order,
    package_requirements, read_lock, valid_name, valid_version, write_lock, DepSource, LockEntry, Manifest,
};
use crate::registry;
use crate::semver::{Req, Version};
use crate::span::SourceMap;
use crate::verify::Linked;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Fail {
    pub message: String,
    pub usage: bool,
}

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Fail { message, usage: false }
    }
}

fn usage(message: impl Into<String>) -> Fail {
    Fail {
        message: message.into(),
        usage: true,
    }
}

type Text = Result<String, String>;

const SKELETON_MAIN: &str = "^ Main entry point\n$message == \"Hello from Fabric\"\nout $message\n";
const SKELETON_TEST: &str = "^ expect: Hello from Fabric\n$message == \"Hello from Fabric\"\nout $message\n";

fn is_url(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://") || text.starts_with("git@") || text.starts_with("file://")
}

fn git(args: &[&str], directory: Option<&Path>) -> Text {
    let mut command = Command::new("git");
    command.args(args);
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let output = command
        .output()
        .map_err(|error| format!("could not launch Git: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("Git command failed: git {}\n{detail}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.is_dir() {
        return Err(format!("{} is not a directory", source.display()));
    }
    fs::create_dir_all(destination).map_err(|e| format!("cannot create {}: {e}", destination.display()))?;
    for entry in fs::read_dir(source).map_err(|e| format!("cannot read {}: {e}", source.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name == ".git" || name == "target" || name == "packages" {
            continue;
        }
        let from = entry.path();
        let to = destination.join(&name);
        if from.is_dir() {
            copy_directory(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("cannot copy {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn url_package_name(source: &str) -> Result<String, String> {
    let trimmed = source.trim_end_matches('/');
    let last = trimmed.rsplit(['/', ':']).next().unwrap_or(trimmed);
    let name = last.strip_suffix(".git").unwrap_or(last).trim();
    if !valid_name(name) {
        return Err(format!("cannot determine a valid package name from '{source}'"));
    }
    Ok(name.to_string())
}

fn project_root(cwd: &Path) -> Result<PathBuf, String> {
    find_root(cwd).ok_or_else(|| "no Fabric.toml found in this directory or any parent".to_string())
}

fn portable(root: &Path, absolute: &Path) -> String {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if let Ok(relative) = absolute.strip_prefix(&root) {
        if !relative.as_os_str().is_empty() {
            return relative.display().to_string();
        }
    }
    let base: Vec<_> = root.components().collect();
    let target: Vec<_> = absolute.components().collect();
    let common = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    if common <= 1 || base.len() - common > 3 {
        return absolute.display().to_string();
    }
    let mut relative = PathBuf::new();
    for _ in common..base.len() {
        relative.push("..");
    }
    for part in &target[common..] {
        relative.push(part);
    }
    relative.display().to_string()
}

fn resolve(base: &Path, path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    if path.is_absolute() { path } else { base.join(path) }
}

fn source_text(source: &DepSource) -> String {
    match source {
        DepSource::Path(path) => format!("path:{path}"),
        DepSource::Git(url) => format!("git:{url}"),
        DepSource::Archive(path) => format!("archive:{path}"),
        DepSource::Version(version) => format!("version:{version}"),
    }
}

fn parse_source(text: &str) -> Option<DepSource> {
    let (kind, rest) = text.split_once(':')?;
    match kind {
        "path" => Some(DepSource::Path(rest.to_string())),
        "git" => Some(DepSource::Git(rest.to_string())),
        "archive" => Some(DepSource::Archive(rest.to_string())),
        _ => None,
    }
}

fn manifest_entry(source: &DepSource) -> Result<String, String> {
    match source {
        DepSource::Path(path) => Ok(format!("{{ path = \"{path}\" }}")),
        DepSource::Git(url) => Ok(format!("{{ git = \"{url}\" }}")),
        DepSource::Archive(path) => Ok(format!("{{ archive = \"{path}\" }}")),
        DepSource::Version(version) => {
            Req::parse(version)?;
            Ok(format!("\"{version}\""))
        }
    }
}

fn locked_version(root: &Path, name: &str) -> Option<Version> {
    let lock = read_lock(root).ok()?;
    let entry = lock.iter().find(|e| e.name == name && e.source.starts_with("registry:"))?;
    Version::parse(entry.version.as_deref()?).ok()
}

fn constraints(root: &Path, name: &str) -> Result<Vec<(String, Req)>, String> {
    let mut found: Vec<(String, Req)> = Vec::new();
    let mut note = |from: &str, dependency: &project::Dependency| -> Result<(), String> {
        if dependency.name == name {
            if let DepSource::Version(text) = &dependency.source {
                let req = Req::parse(text).map_err(|e| format!("{from} requires '{name}' = \"{text}\": {e}"))?;
                if !found.iter().any(|(who, other)| who == from && other.text() == req.text()) {
                    found.push((from.to_string(), req));
                }
            }
        }
        Ok(())
    };
    if let Ok(project) = load_project(root) {
        for dependency in &project.manifest.dependencies {
            note("Fabric.toml", dependency)?;
        }
    }
    for other in installed_packages(root) {
        if other != name {
            for dependency in package_requirements(root, &other) {
                note(&other, &dependency)?;
            }
        }
    }
    Ok(found)
}

fn installed_version(root: &Path, name: &str) -> Option<Version> {
    Version::parse(&installed_manifest(root, name)?.version?).ok()
}

fn lock_dependencies(root: &Path, name: &str) -> Vec<String> {
    let mut found: Vec<String> = package_requirements(root, name)
        .iter()
        .map(|dependency| match installed_version(root, &dependency.name) {
            Some(version) => format!("{}@{version}", dependency.name),
            None => dependency.name.clone(),
        })
        .collect();
    found.sort();
    found
}

fn check_installed(root: &Path, requester: &str, dependency: &project::Dependency) -> Result<(), String> {
    let DepSource::Version(text) = &dependency.source else { return Ok(()) };
    let req = Req::parse(text).map_err(|e| format!("{requester} requires '{}' = \"{text}\": {e}", dependency.name))?;
    match installed_version(root, &dependency.name) {
        Some(version) if !req.matches(&version) => Err(format!(
            "{requester} needs '{}' {req} but {version} is installed; run `fpm update` or change the requirement",
            dependency.name
        )),
        _ => Ok(()),
    }
}

fn blank_manifest(name: &str) -> Manifest {
    Manifest {
        name: name.to_string(),
        version: None,
        entry: "src/main.f".to_string(),
        description: None,
        license: None,
        authors: Vec::new(),
        dependencies: Vec::new(),
        bindings: Vec::new(),
    }
}

fn installed_manifest(root: &Path, name: &str) -> Option<Manifest> {
    let dir = root.join("packages").join(name);
    if !dir.is_dir() {
        return None;
    }
    match fs::read_to_string(dir.join("Fabric.toml")) {
        Ok(text) => project::parse_manifest(&text, name).ok().or_else(|| Some(blank_manifest(name))),
        Err(_) => Some(blank_manifest(name)),
    }
}

fn declare(root: &Path, name: &str, source: &DepSource) -> Result<(), String> {
    let path = root.join("Fabric.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("cannot read Fabric.toml: {e}"))?;
    let manifest = project::parse_manifest(&text, name)?;
    if manifest.dependencies.iter().any(|d| d.name == name) {
        return Err(format!("dependency '{name}' is already declared"));
    }
    let line = format!("{name} = {}", manifest_entry(source)?);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match lines.iter().position(|l| l.trim() == "[dependencies]") {
        Some(header) => {
            let mut end = lines.len();
            for (index, candidate) in lines.iter().enumerate().skip(header + 1) {
                if candidate.trim().starts_with('[') {
                    end = index;
                    break;
                }
            }
            let mut at = header + 1;
            for index in header + 1..end {
                if !lines[index].trim().is_empty() {
                    at = index + 1;
                }
            }
            lines.insert(at, line);
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[dependencies]".to_string());
            lines.push(line);
        }
    }
    fs::write(&path, lines.join("\n") + "\n").map_err(|e| format!("cannot write Fabric.toml: {e}"))
}

fn undeclare(root: &Path, name: &str) -> Result<(), String> {
    let path = root.join("Fabric.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("cannot read Fabric.toml: {e}"))?;
    let mut kept = Vec::new();
    let mut in_dependencies = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_dependencies = trimmed == "[dependencies]";
        }
        if in_dependencies && trimmed.split('=').next().map(|k| k.trim().trim_matches('"')) == Some(name) {
            continue;
        }
        kept.push(line);
    }
    fs::write(&path, kept.join("\n") + "\n").map_err(|e| format!("cannot write Fabric.toml: {e}"))
}

fn lock_upsert(root: &Path, entry: LockEntry) -> Result<(), String> {
    let mut entries = read_lock(root)?;
    entries.retain(|e| e.name != entry.name);
    entries.push(entry);
    write_lock(root, &entries)
}

fn lock_remove(root: &Path, name: &str) -> Result<(), String> {
    let mut entries = read_lock(root)?;
    let before = entries.len();
    entries.retain(|e| e.name != name);
    if entries.len() != before || root.join("Fabric.lock").is_file() {
        write_lock(root, &entries)?;
    }
    Ok(())
}

fn fetch_into(root: &Path, name: &str, source: &DepSource, base: &Path, destination: &Path) -> Result<PathBuf, String> {
    match source {
        DepSource::Path(path) => {
            let origin = resolve(base, path);
            copy_directory(&origin, destination)?;
            Ok(origin)
        }
        DepSource::Git(url) => {
            git(&["clone", "--depth", "1", url, &destination.to_string_lossy()], None)?;
            Ok(destination.to_path_buf())
        }
        DepSource::Archive(path) => {
            let file = resolve(base, path);
            let bytes = fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
            let (header, entries) = pkg::decode_archive(&bytes)?;
            if header.name != name {
                return Err(format!(
                    "archive {} contains package '{}', not '{name}'",
                    file.display(),
                    header.name
                ));
            }
            pkg::unpack_entries(&entries, destination)?;
            Ok(destination.to_path_buf())
        }
        DepSource::Version(version) => {
            let req = Req::parse(version)?;
            let release = registry::pick(root, name, &[("request".to_string(), req)], None)?;
            registry::materialize(&release, destination)?;
            Ok(destination.to_path_buf())
        }
    }
}

fn install_source(
    root: &Path,
    name: &str,
    source: &DepSource,
    base: &Path,
    depth: usize,
    out: &mut String,
) -> Result<(), String> {
    if !valid_name(name) {
        return Err(format!("invalid package name '{name}'"));
    }
    if depth > 16 {
        return Err(format!("dependency chain too deep while installing '{name}'"));
    }
    let packages = root.join("packages");
    fs::create_dir_all(&packages).map_err(|e| format!("cannot create packages directory: {e}"))?;
    let destination = packages.join(name);
    if destination.exists() {
        return Err(format!("package '{name}' is already installed"));
    }

    let release = match source {
        DepSource::Version(text) => {
            let req = Req::parse(text).map_err(|e| format!("'{name}' = \"{text}\": {e}"))?;
            let mut wanted = constraints(root, name)?;
            let who = if depth == 0 { "Fabric.toml" } else { "a dependency" };
            if !wanted.iter().any(|(_, other)| other.text() == req.text()) {
                wanted.push((who.to_string(), req));
            }
            Some(registry::pick(root, name, &wanted, locked_version(root, name).as_ref())?)
        }
        _ => None,
    };
    let fetched = match &release {
        Some(release) => registry::materialize(release, &destination).map(|_| destination.clone()),
        None => fetch_into(root, name, source, base, &destination),
    };
    let origin = match fetched {
        Ok(origin) => origin,
        Err(error) => {
            let _ = fs::remove_dir_all(&destination);
            return Err(error);
        }
    };

    let finish = || -> Result<(Option<String>, Vec<project::Dependency>), String> {
        if !destination.join("src/lib.f").is_file() {
            return Err(format!("package '{name}' has no src/lib.f module"));
        }
        let manifest = match fs::read_to_string(destination.join("Fabric.toml")) {
            Ok(text) => project::parse_manifest(&text, name)
                .map_err(|e| format!("package '{name}' has an invalid Fabric.toml: {e}"))?,
            Err(_) => blank_manifest(name),
        };
        if let Some(version) = &manifest.version {
            if !valid_version(version) {
                return Err(format!("package '{name}' has an invalid version '{version}'"));
            }
        }
        Ok((manifest.version, manifest.dependencies))
    };
    let (version, dependencies) = match finish() {
        Ok(found) => found,
        Err(error) => {
            let _ = fs::remove_dir_all(&destination);
            return Err(error);
        }
    };

    let dependency_base = match source {
        DepSource::Path(_) => origin,
        _ => destination.clone(),
    };
    for dependency in dependencies {
        if packages.join(&dependency.name).exists() {
            if let Err(error) = check_installed(root, name, &dependency) {
                let _ = fs::remove_dir_all(&destination);
                return Err(error);
            }
            continue;
        }
        if let Err(error) = install_source(root, &dependency.name, &dependency.source, &dependency_base, depth + 1, out) {
            let _ = fs::remove_dir_all(&destination);
            return Err(format!("dependency of '{name}': {error}"));
        }
    }

    let checksum = pkg::tree_hash(&destination)?;
    let lock_source = match (&release, &version) {
        (Some(release), _) => format!("registry:{name}@{}", release.version),
        _ => source_text(source),
    };
    lock_upsert(
        root,
        LockEntry {
            name: name.to_string(),
            version: version.clone(),
            source: lock_source,
            checksum: Some(checksum),
            dependencies: lock_dependencies(root, name),
        },
    )?;
    match version {
        Some(version) => out.push_str(&format!("Installed {name} {version}\n")),
        None => out.push_str(&format!("Installed {name}\n")),
    }
    out.push_str(&format!("  packages/{name}/src/lib.f\n"));
    Ok(())
}

pub fn install_declared(root: &Path) -> Text {
    let project = load_project(root)?;
    fs::create_dir_all(root.join("packages")).map_err(|e| format!("cannot create packages directory: {e}"))?;
    if project.manifest.dependencies.is_empty() {
        return Ok("No dependencies declared.\n".to_string());
    }
    let mut out = String::new();
    for dependency in &project.manifest.dependencies {
        if root.join("packages").join(&dependency.name).exists() {
            out.push_str(&format!("{}: already installed\n", dependency.name));
            continue;
        }
        install_source(root, &dependency.name, &dependency.source, root, 0, &mut out)?;
    }
    Ok(out)
}

pub fn install_spec(root: &Path, cwd: &Path, spec: &str) -> Text {
    let registry_spec = !is_url(spec) && !resolve(cwd, spec).exists() && {
        let name = spec.split('@').next().unwrap_or("");
        valid_name(name) && !spec.contains('/') && !spec.contains('\\')
    };
    let (name, source) = if registry_spec {
        let (name, requirement) = match spec.split_once('@') {
            Some((name, requirement)) => (name.to_string(), requirement.to_string()),
            None => {
                let latest = registry::pick(root, spec, &[("latest".to_string(), Req::any())], None)?;
                (spec.to_string(), format!("^{}", latest.version))
            }
        };
        Req::parse(&requirement)?;
        (name, DepSource::Version(requirement))
    } else if is_url(spec) {
        (url_package_name(spec)?, DepSource::Git(spec.to_string()))
    } else {
        let given = resolve(cwd, spec);
        let absolute = given
            .canonicalize()
            .map_err(|e| format!("cannot resolve '{spec}': {e}"))?;
        if absolute.is_file() {
            let bytes = fs::read(&absolute).map_err(|e| format!("cannot read {}: {e}", absolute.display()))?;
            let (header, _) = pkg::decode_archive(&bytes)?;
            (header.name, DepSource::Archive(portable(root, &absolute)))
        } else {
            let fallback = absolute
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = fs::read_to_string(absolute.join("Fabric.toml"))
                .ok()
                .and_then(|text| project::parse_manifest(&text, &fallback).ok())
                .map(|m| m.name)
                .unwrap_or(fallback);
            (name, DepSource::Path(portable(root, &absolute)))
        }
    };
    let manifest = load_project(root)?.manifest;
    if manifest.dependencies.iter().any(|d| d.name == name) {
        return Err(format!(
            "dependency '{name}' is already declared; run `fpm install` to install declared dependencies"
        ));
    }
    let mut out = String::new();
    install_source(root, &name, &source, root, 0, &mut out)?;
    declare(root, &name, &source)?;
    Ok(out)
}

pub fn uninstall(root: &Path, name: &str, force: bool) -> Text {
    if !valid_name(name) {
        return Err("invalid package name".to_string());
    }
    let package = root.join("packages").join(name);
    if !package.exists() {
        return Err(format!("package '{name}' is not installed"));
    }
    let dependents: Vec<String> = installed_packages(root)
        .into_iter()
        .filter(|other| other != name && package_dependencies(root, other).iter().any(|d| d == name))
        .collect();
    if !dependents.is_empty() && !force {
        return Err(format!(
            "package '{name}' is required by {}; use --force to remove it anyway",
            dependents.join(", ")
        ));
    }
    fs::remove_dir_all(&package).map_err(|e| format!("cannot remove {}: {e}", package.display()))?;
    undeclare(root, name)?;
    lock_remove(root, name)?;
    Ok(format!("Uninstalled {name}\n"))
}

fn lock_source_for(root: &Path, name: &str, lock: &[LockEntry]) -> String {
    if let Some(entry) = lock.iter().find(|e| e.name == name) {
        if entry.source.starts_with("registry:") {
            if let Some(version) = installed_version(root, name) {
                return format!("registry:{name}@{version}");
            }
        }
        if !entry.source.is_empty() {
            return entry.source.clone();
        }
    }
    if let Ok(project) = load_project(root) {
        if let Some(dependency) = project.manifest.dependencies.iter().find(|d| d.name == name) {
            if let (DepSource::Version(_), Some(version)) = (&dependency.source, installed_version(root, name)) {
                return format!("registry:{name}@{version}");
            }
            return source_text(&dependency.source);
        }
    }
    let dir = root.join("packages").join(name);
    if dir.join(".git").exists() {
        if let Ok(url) = git(&["remote", "get-url", "origin"], Some(&dir)) {
            return format!("git:{url}");
        }
    }
    "local".to_string()
}

fn refresh_lock(root: &Path) -> Result<usize, String> {
    let lock = read_lock(root)?;
    let mut entries = Vec::new();
    for name in installed_packages(root) {
        let manifest = installed_manifest(root, &name);
        entries.push(LockEntry {
            version: manifest.and_then(|m| m.version),
            source: lock_source_for(root, &name, &lock),
            checksum: Some(pkg::tree_hash(&root.join("packages").join(&name))?),
            dependencies: lock_dependencies(root, &name),
            name,
        });
    }
    write_lock(root, &entries)?;
    Ok(entries.len())
}

pub fn update(root: &Path) -> Text {
    let packages = root.join("packages");
    if !packages.exists() || installed_packages(root).is_empty() {
        return Ok("No packages installed.\n".to_string());
    }
    let lock = read_lock(root)?;
    let mut out = String::new();
    let mut updated = 0;
    let mut synced = 0;
    let mut upgraded = 0;
    for name in installed_packages(root) {
        let dir = packages.join(&name);
        if lock.iter().any(|e| e.name == name && e.source.starts_with("registry:")) {
            let wanted = constraints(root, &name)?;
            let release = registry::pick(root, &name, &wanted, None)?;
            let before = installed_version(root, &name);
            if before.as_ref() != Some(&release.version) {
                let staging = packages.join(format!(".{name}.staging"));
                let _ = fs::remove_dir_all(&staging);
                registry::materialize(&release, &staging)?;
                fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
                fs::rename(&staging, &dir).map_err(|e| e.to_string())?;
                let from = before.map(|v| v.to_string()).unwrap_or_else(|| "?".into());
                out.push_str(&format!("Upgraded {name} {from} -> {}\n", release.version));
                for dependency in package_requirements(root, &name) {
                    if packages.join(&dependency.name).exists() {
                        check_installed(root, &name, &dependency)?;
                    } else {
                        install_source(root, &dependency.name, &dependency.source, &dir, 1, &mut out)?;
                    }
                }
                upgraded += 1;
            }
            continue;
        }
        if dir.join(".git").exists() {
            out.push_str(&format!("Updating {name}...\n"));
            git(&["pull", "--ff-only"], Some(&dir))?;
            updated += 1;
            continue;
        }
        let source = lock.iter().find(|e| e.name == name).and_then(|e| parse_source(&e.source));
        if let Some(DepSource::Path(path)) = source {
            let origin = resolve(root, &path);
            if origin.is_dir() {
                let before = pkg::tree_hash(&dir)?;
                let staging = packages.join(format!(".{name}.staging"));
                let _ = fs::remove_dir_all(&staging);
                copy_directory(&origin, &staging)?;
                if pkg::tree_hash(&staging)? == before {
                    fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
                } else {
                    fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
                    fs::rename(&staging, &dir).map_err(|e| e.to_string())?;
                    out.push_str(&format!("Synced {name} from {path}\n"));
                    synced += 1;
                }
            }
        }
    }
    out.push_str(&format!("Updated {updated} Git package(s).\n"));
    if upgraded > 0 {
        out.push_str(&format!("Upgraded {upgraded} registry package(s).\n"));
    }
    if synced > 0 {
        out.push_str(&format!("Synced {synced} local package(s).\n"));
    }
    refresh_lock(root)?;
    Ok(out)
}

pub fn available(root: &Path, name: Option<&str>) -> Text {
    let mut out = String::new();
    match name {
        Some(name) => {
            let found = registry::releases(root, name);
            if found.is_empty() {
                return Err(format!("no package named '{name}' in the registry"));
            }
            out.push_str(&format!("{name}:\n"));
            for release in found {
                out.push_str(&format!("  {} ({})\n", release.version, release.describe()));
            }
        }
        None => {
            let mut names: Vec<String> = registry::all_releases(root).into_iter().map(|r| r.name).collect();
            names.sort();
            names.dedup();
            if names.is_empty() {
                return Ok("The registry is empty.\n".to_string());
            }
            out.push_str("Available packages:\n");
            for name in names {
                let found = registry::releases(root, &name);
                let versions: Vec<String> = found.iter().map(|r| r.version.to_string()).collect();
                out.push_str(&format!("  {name} {}\n", versions.join(", ")));
            }
        }
    }
    Ok(out)
}

pub fn list(root: &Path) -> Text {
    let names = installed_packages(root);
    if names.is_empty() {
        return Ok("No packages installed.\n".to_string());
    }
    let lock = read_lock(root).unwrap_or_default();
    let mut out = String::from("Installed packages:\n");
    for name in names {
        let version = installed_manifest(root, &name)
            .and_then(|m| m.version)
            .unwrap_or_else(|| "-".to_string());
        let source = lock_source_for(root, &name, &lock);
        let kind = source.split(':').next().unwrap_or("local");
        out.push_str(&format!("  {name} {version} ({kind})\n"));
    }
    Ok(out)
}

pub fn info(root: &Path, name: &str) -> Text {
    let package = root.join("packages").join(name);
    if !package.is_dir() {
        return Err(format!("package '{name}' is not installed"));
    }
    let manifest = installed_manifest(root, name).unwrap_or_else(|| blank_manifest(name));
    let lock = read_lock(root).unwrap_or_default();
    let mut out = format!("Package: {name}\n");
    if let Some(version) = &manifest.version {
        out.push_str(&format!("Version: {version}\n"));
    }
    if let Some(description) = &manifest.description {
        out.push_str(&format!("Description: {description}\n"));
    }
    if let Some(license) = &manifest.license {
        out.push_str(&format!("License: {license}\n"));
    }
    if !manifest.authors.is_empty() {
        out.push_str(&format!("Authors: {}\n", manifest.authors.join(", ")));
    }
    out.push_str(&format!("Location: {}\n", package.display()));
    out.push_str(&format!(
        "Module: {}\n",
        if package.join("src/lib.f").is_file() {
            "src/lib.f"
        } else {
            "missing src/lib.f"
        }
    ));
    if package.join(".git").exists() {
        out.push_str("Source: Git repository\n");
    } else {
        out.push_str("Source: Local package\n");
    }
    out.push_str(&format!("Origin: {}\n", lock_source_for(root, name, &lock)));
    if !manifest.dependencies.is_empty() {
        let names: Vec<&str> = manifest.dependencies.iter().map(|d| d.name.as_str()).collect();
        out.push_str(&format!("Dependencies: {}\n", names.join(", ")));
    }
    let dependents: Vec<String> = installed_packages(root)
        .into_iter()
        .filter(|other| other != name && package_dependencies(root, other).iter().any(|d| d == name))
        .collect();
    if !dependents.is_empty() {
        out.push_str(&format!("Required by: {}\n", dependents.join(", ")));
    }
    out.push_str(&format!("Checksum: {}\n", pkg::tree_hash(&package)?));
    Ok(out)
}

fn render_tree(root: &Path, names: &[String], prefix: &str, path: &mut Vec<String>, out: &mut String) {
    for (index, name) in names.iter().enumerate() {
        let last = index + 1 == names.len();
        let manifest = installed_manifest(root, name);
        let label = match &manifest {
            Some(m) => format!("{name} {}", m.version.clone().unwrap_or_else(|| "-".to_string())),
            None => format!("{name} (not installed)"),
        };
        let cycle = path.contains(name);
        out.push_str(&format!(
            "{prefix}{}{label}{}\n",
            if last { "└── " } else { "├── " },
            if cycle { " (*)" } else { "" }
        ));
        let Some(manifest) = manifest else { continue };
        if cycle {
            continue;
        }
        path.push(name.clone());
        let children: Vec<String> = manifest.dependencies.iter().map(|d| d.name.clone()).collect();
        let next = format!("{prefix}{}", if last { "    " } else { "│   " });
        render_tree(root, &children, &next, path, out);
        path.pop();
    }
}

pub fn tree(root: &Path) -> Text {
    let project = load_project(root)?;
    let mut out = format!(
        "{} {}\n",
        project.manifest.name,
        project.manifest.version.clone().unwrap_or_else(|| "-".to_string())
    );
    let names: Vec<String> = project.manifest.dependencies.iter().map(|d| d.name.clone()).collect();
    render_tree(root, &names, "", &mut Vec::new(), &mut out);
    Ok(out)
}

pub fn verify_project(root: &Path) -> Text {
    let project = load_project(root)?;
    let installed = installed_packages(root);
    let lock = read_lock(root)?;
    let mut problems = project.problems();

    for dependency in &project.manifest.dependencies {
        if !installed.contains(&dependency.name) {
            problems.push(format!(
                "declared dependency `{}` is not installed (run `fpm install`)",
                dependency.name
            ));
        }
    }
    for dependency in &project.manifest.dependencies {
        if installed.contains(&dependency.name) {
            if let Err(error) = check_installed(root, "Fabric.toml", dependency) {
                problems.push(error);
            }
        }
    }
    for name in &installed {
        for dependency in package_requirements(root, name) {
            if installed.contains(&dependency.name) {
                if let Err(error) = check_installed(root, name, &dependency) {
                    problems.push(error);
                }
            }
        }
        if let Some(entry) = lock.iter().find(|e| &e.name == name) {
            let found = installed_version(root, name).map(|v| v.to_string());
            if entry.version.is_some() && found.is_some() && entry.version != found {
                problems.push(format!(
                    "`{name}` is locked at {} but {} is installed (run `fpm lock`)",
                    entry.version.clone().unwrap_or_default(),
                    found.unwrap_or_default()
                ));
            }
        }
        let declared = project.manifest.dependencies.iter().any(|d| &d.name == name);
        let required = installed
            .iter()
            .any(|other| other != name && package_dependencies(root, other).iter().any(|d| d == name));
        if !declared && !required {
            problems.push(format!("installed package `{name}` is not declared in Fabric.toml"));
        }
        let dir = root.join("packages").join(name);
        if !dir.join("src/lib.f").is_file() {
            problems.push(format!("package `{name}` has no src/lib.f module"));
        }
        match lock.iter().find(|e| &e.name == name) {
            None => problems.push(format!("`{name}` is missing from Fabric.lock (run `fpm lock`)")),
            Some(entry) => {
                if let Some(expected) = &entry.checksum {
                    if &pkg::tree_hash(&dir)? != expected {
                        problems.push(format!("`{name}` was modified after it was locked (checksum mismatch)"));
                    }
                }
            }
        }
        for dependency in package_dependencies(root, name) {
            if !installed.contains(&dependency) {
                problems.push(format!("package `{name}` requires `{dependency}`, which is not installed"));
            }
        }
    }
    for entry in &lock {
        if !installed.contains(&entry.name) {
            problems.push(format!("Fabric.lock lists `{}`, which is not installed", entry.name));
        }
    }
    if let Err(error) = package_order(root) {
        problems.push(error);
    }

    if problems.is_empty() {
        Ok(format!(
            "Verified {} ({} package(s)): no problems\n",
            project.manifest.name,
            installed.len()
        ))
    } else {
        let mut out = String::new();
        for problem in &problems {
            out.push_str(&format!("problem: {problem}\n"));
        }
        out.push_str(&format!("{} problem(s) found", problems.len()));
        Err(out)
    }
}

pub fn lock(root: &Path) -> Text {
    load_project(root)?;
    let count = refresh_lock(root)?;
    Ok(format!("Locked {count} package(s) in Fabric.lock\n"))
}

pub fn clean(root: &Path) -> Text {
    let target = root.join("target");
    if !target.is_dir() {
        return Ok("Nothing to clean.\n".to_string());
    }
    fs::remove_dir_all(&target).map_err(|e| format!("cannot remove {}: {e}", target.display()))?;
    Ok("Removed target/\n".to_string())
}

pub fn package(root: &Path, out_dir: Option<&Path>) -> Text {
    let project = load_project(root)?;
    let problems = project.problems();
    if !problems.is_empty() {
        let list: Vec<String> = problems.iter().map(|p| format!("  {p}")).collect();
        return Err(format!("cannot package {}:\n{}", project.manifest.name, list.join("\n")));
    }
    let version = project.manifest.version.clone().unwrap_or_default();
    let entry_path = project.entry_path();
    let entry_text = fs::read_to_string(&entry_path)
        .map_err(|e| format!("cannot read {}: {e}", entry_path.display()))?;
    let sources = collect_sources(&entry_path, &entry_text)?;
    let mut map = SourceMap::new();
    let build = driver::compile(&mut map, sources, None, &Linked::new());
    if !build.ok() {
        return Err(format!(
            "cannot package {}: the project does not compile\n{}",
            project.manifest.name,
            render_all(&map, &build.diags, false).trim_end()
        ));
    }

    let names = pkg::collect_package_files(root)?;
    let mut files = Vec::new();
    for name in &names {
        let data = fs::read(root.join(name)).map_err(|e| format!("cannot read {name}: {e}"))?;
        files.push((name.clone(), data));
    }
    let archive = pkg::encode_archive(&project.manifest.name, &version, &project.manifest.entry, &files);
    let directory = match out_dir {
        Some(dir) => dir.to_path_buf(),
        None => root.join("target").join("package"),
    };
    fs::create_dir_all(&directory).map_err(|e| format!("cannot create {}: {e}", directory.display()))?;
    let output = directory.join(format!("{}-{version}.fpkg", project.manifest.name));
    fs::write(&output, &archive).map_err(|e| format!("cannot write {}: {e}", output.display()))?;

    let mut out = format!("Packaged {} {version}\n", project.manifest.name);
    out.push_str(&format!("  files: {}\n", files.len()));
    out.push_str(&format!("  size: {} bytes\n", archive.len()));
    out.push_str(&format!("  sha256: {}\n", pkg::sha256_hex(&archive)));
    out.push_str(&format!("  output: {}\n", output.display()));
    if !names.iter().any(|n| n == "src/lib.f") {
        out.push_str("  note: no src/lib.f, so this package cannot be installed as a dependency\n");
    }
    Ok(out)
}

pub fn inspect(file: &Path) -> Text {
    let bytes = fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let (header, entries) = pkg::decode_archive(&bytes)?;
    let mut out = format!("Package: {} {}\n", header.name, header.version);
    out.push_str(&format!("Entry: {}\n", header.entry));
    out.push_str(&format!("Files: {}\n", header.files));
    out.push_str(&format!("Archive sha256: {}\n", pkg::sha256_hex(&bytes)));
    for entry in &entries {
        out.push_str(&format!(
            "  {:>8}  {}  {}\n",
            entry.data.len(),
            &entry.sha256[..12.min(entry.sha256.len())],
            entry.path
        ));
    }
    out.push_str("Checksums: ok\n");
    Ok(out)
}

pub fn unpack(file: &Path, destination: Option<&Path>) -> Text {
    let bytes = fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let (header, entries) = pkg::decode_archive(&bytes)?;
    let target = match destination {
        Some(dir) => dir.to_path_buf(),
        None => PathBuf::from(format!("{}-{}", header.name, header.version)),
    };
    if target.exists() {
        return Err(format!("'{}' already exists", target.display()));
    }
    pkg::unpack_entries(&entries, &target)?;
    Ok(format!(
        "Unpacked {} {} ({} files) into {}\n",
        header.name,
        header.version,
        entries.len(),
        target.display()
    ))
}

fn scaffold(root: &Path, name: &str, only_missing: bool) -> Result<Vec<String>, String> {
    let files = [
        (
            "Fabric.toml",
            format!("name = \"{name}\"\nversion = \"0.1.0\"\nentry = \"src/main.f\"\n\n[dependencies]\n"),
        ),
        ("src/main.f", SKELETON_MAIN.to_string()),
        ("tests/smoke.f", SKELETON_TEST.to_string()),
        (".gitignore", "target/\n".to_string()),
    ];
    let mut created = Vec::new();
    for (relative, content) in files {
        let path = root.join(relative);
        if only_missing && path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::write(&path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        created.push(relative.to_string());
    }
    Ok(created)
}

pub fn new_project(cwd: &Path, name: &str) -> Text {
    if !valid_name(name) {
        return Err("project names may contain only letters, numbers, '_' and '-'".to_string());
    }
    let root = cwd.join(name);
    if root.exists() {
        return Err(format!("'{name}' already exists"));
    }
    let created = scaffold(&root, name, false)?;
    let mut out = format!("Created Fabric project '{name}'\n");
    for file in created.iter().filter(|f| f.as_str() != ".gitignore") {
        out.push_str(&format!("  {name}/{file}\n"));
    }
    Ok(out)
}

pub fn init(root: &Path) -> Text {
    if root.join("Fabric.toml").exists() {
        return Err("this directory already contains Fabric.toml".to_string());
    }
    let name = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "fabric_project".to_string());
    if !valid_name(&name) {
        return Err("directory name is not a valid Fabric project name".to_string());
    }
    scaffold(root, &name, true)?;
    Ok(format!("Initialized Fabric project '{name}'\n"))
}

pub fn help() -> String {
    format!(
        "fpm {VERSION} — Fabric package manager

USAGE:
    fpm <COMMAND> [ARGUMENTS]

PROJECTS:
    fpm new <NAME>              Create a project
    fpm init                    Initialize this directory

DEPENDENCIES:
    fpm install                 Install declared dependencies
    fpm install <SOURCE>        Install a local directory, Git URL, or .fpkg archive
    fpm install <NAME>[@REQ]    Install from the offline registry (semver range, e.g. linear@^0.1)
    fpm available [NAME]        List registry packages and versions
    fpm uninstall <NAME>        Remove a dependency (--force ignores dependents)
    fpm update                  Update Git and registry packages and re-sync local ones
    fpm list                    List installed packages
    fpm info <NAME>             Show package information
    fpm tree                    Show the dependency tree
    fpm verify                  Check manifest, lock file, and installed packages
    fpm lock                    Regenerate Fabric.lock

PACKAGING:
    fpm package [--out DIR]     Build a checksummed .fpkg archive of this project
    fpm inspect <FILE.fpkg>     List and verify an archive
    fpm unpack <FILE.fpkg> [DIR]  Extract an archive

BUILD:
    fpm check [FILE]            Check a project
    fpm build [FILE]            Build a project
    fpm run [FILE]              Run a project
    fpm test [PATH]             Run Fabric tests
    fpm clean                   Remove build output

    --version                   Display version
    --help                      Display this help
"
    )
}

pub fn execute(args: &[String], cwd: &Path) -> Result<String, Fail> {
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let flags: Vec<&str> = rest.iter().copied().filter(|a| a.starts_with("--")).collect();
    let plain: Vec<&str> = rest.iter().copied().filter(|a| !a.starts_with("--")).collect();
    let force = flags.contains(&"--force");

    match (args[0].as_str(), plain.as_slice()) {
        ("new", [name]) => Ok(new_project(cwd, name)?),
        ("init", []) => Ok(init(cwd)?),
        ("install", []) => Ok(install_declared(&project_root(cwd)?)?),
        ("install", [spec]) => Ok(install_spec(&project_root(cwd)?, cwd, spec)?),
        ("uninstall", [name]) => Ok(uninstall(&project_root(cwd)?, name, force)?),
        ("available", []) => Ok(available(&project_root(cwd)?, None)?),
        ("available", [name]) => Ok(available(&project_root(cwd)?, Some(name))?),
        ("update", []) => Ok(update(&project_root(cwd)?)?),
        ("list", []) => Ok(list(&project_root(cwd)?)?),
        ("info", [name]) => Ok(info(&project_root(cwd)?, name)?),
        ("tree", []) => Ok(tree(&project_root(cwd)?)?),
        ("verify", []) => Ok(verify_project(&project_root(cwd)?)?),
        ("lock", []) => Ok(lock(&project_root(cwd)?)?),
        ("clean", []) => Ok(clean(&project_root(cwd)?)?),
        ("package", []) if flags.contains(&"--out") => Err(usage("`--out` needs a directory")),
        ("package", []) => Ok(package(&project_root(cwd)?, None)?),
        ("package", [dir]) if rest.first() == Some(&"--out") => {
            Ok(package(&project_root(cwd)?, Some(&resolve(cwd, dir)))?)
        }
        ("inspect", [file]) => Ok(inspect(&resolve(cwd, file))?),
        ("unpack", [file]) => Ok(unpack(&resolve(cwd, file), None)?),
        ("unpack", [file, dir]) => Ok(unpack(&resolve(cwd, file), Some(&resolve(cwd, dir)))?),
        (command, _) => Err(usage(format!("invalid command or arguments: {command}"))),
    }
}

pub fn main_with(args: Vec<String>) -> i32 {
    if args.is_empty() || args[0] == "--help" || args[0] == "help" {
        print!("{}", help());
        return 0;
    }
    if args[0] == "--version" {
        println!("fpm {VERSION}");
        return 0;
    }
    if matches!(args[0].as_str(), "check" | "build" | "run" | "test") {
        return crate::cli::main_with(args);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match execute(&args, &cwd) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(fail) if fail.usage => {
            eprintln!("fpm: {}", fail.message);
            eprintln!("Run 'fpm --help' for usage.");
            2
        }
        Err(fail) => {
            eprintln!("fpm: {}", fail.message);
            1
        }
    }
}
