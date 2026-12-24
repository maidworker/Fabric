use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::pkg;
use crate::project::parse_manifest;
use crate::semver::{Req, Version};

pub struct Bundled {
    pub name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

pub const BUNDLED: &[Bundled] = &[
    Bundled {
        name: "linear",
        files: &[
            ("Fabric.toml", include_str!("../packages/linear/Fabric.toml")),
            ("src/lib.f", include_str!("../packages/linear/src/lib.f")),
        ],
    },
    Bundled {
        name: "glyphs",
        files: &[
            ("Fabric.toml", include_str!("../packages/glyphs/Fabric.toml")),
            ("src/lib.f", include_str!("../packages/glyphs/src/lib.f")),
        ],
    },
];

#[derive(Clone)]
pub enum Origin {
    Bundled(&'static Bundled),
    Archive(PathBuf),
    Directory(PathBuf),
}

#[derive(Clone)]
pub struct Release {
    pub name: String,
    pub version: Version,
    pub origin: Origin,
}

impl Release {
    pub fn describe(&self) -> String {
        match &self.origin {
            Origin::Bundled(_) => "bundled with fabric".to_string(),
            Origin::Archive(path) | Origin::Directory(path) => path.display().to_string(),
        }
    }
}

pub fn search_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.join("registry")];
    if let Some(value) = std::env::var_os("FABRIC_REGISTRY") {
        dirs.extend(std::env::split_paths(&value));
    }
    dirs
}

fn scan(dir: &Path, found: &mut Vec<Release>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("fpkg") {
            let Ok(bytes) = fs::read(&path) else { continue };
            let Ok((header, _)) = pkg::decode_archive(&bytes) else { continue };
            if let Ok(version) = Version::parse(&header.version) {
                found.push(Release { name: header.name, version, origin: Origin::Archive(path) });
            }
        } else if path.is_dir() {
            let Ok(text) = fs::read_to_string(path.join("Fabric.toml")) else { continue };
            let fallback = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let Ok(manifest) = parse_manifest(&text, &fallback) else { continue };
            if let Some(version) = manifest.version.and_then(|text| Version::parse(&text).ok()) {
                found.push(Release { name: manifest.name, version, origin: Origin::Directory(path) });
            }
        }
    }
}

pub fn all_releases(root: &Path) -> Vec<Release> {
    let mut found = Vec::new();
    for dir in search_dirs(root) {
        scan(&dir, &mut found);
    }
    for bundled in BUNDLED {
        let Some((_, manifest)) = bundled.files.iter().find(|(path, _)| *path == "Fabric.toml") else { continue };
        let Ok(parsed) = parse_manifest(manifest, bundled.name) else { continue };
        if let Some(version) = parsed.version.and_then(|text| Version::parse(&text).ok()) {
            found.push(Release { name: bundled.name.to_string(), version, origin: Origin::Bundled(bundled) });
        }
    }
    found
}

pub fn releases(root: &Path, name: &str) -> Vec<Release> {
    let mut found: Vec<Release> = all_releases(root).into_iter().filter(|release| release.name == name).collect();
    found.sort_by(|a, b| b.version.cmp(&a.version));
    let mut seen = BTreeMap::new();
    found.retain(|release| seen.insert(release.version.to_string(), ()).is_none());
    found
}

pub fn pick(root: &Path, name: &str, requirements: &[(String, Req)], locked: Option<&Version>) -> Result<Release, String> {
    let available = releases(root, name);
    if available.is_empty() {
        return Err(format!("no package named '{name}' in the registry (searched {})", describe_dirs(root)));
    }
    let satisfies = |release: &Release| requirements.iter().all(|(_, req)| req.matches(&release.version));
    if let Some(version) = locked {
        if let Some(release) = available.iter().find(|release| &release.version == version && satisfies(release)) {
            return Ok(release.clone());
        }
    }
    available.iter().find(|release| satisfies(release)).cloned().ok_or_else(|| {
        let wanted: Vec<String> = requirements.iter().map(|(from, req)| format!("{from} needs {req}")).collect();
        let have: Vec<String> = available.iter().map(|release| release.version.to_string()).collect();
        format!("no version of '{name}' satisfies every requirement ({}); available: {}", wanted.join(", "), have.join(", "))
    })
}

fn describe_dirs(root: &Path) -> String {
    let mut dirs: Vec<String> = search_dirs(root).iter().map(|dir| dir.display().to_string()).collect();
    dirs.push("the packages bundled with fabric".into());
    dirs.join(", ")
}

pub fn materialize(release: &Release, destination: &Path) -> Result<(), String> {
    match &release.origin {
        Origin::Bundled(bundled) => {
            for (path, text) in bundled.files {
                let target = destination.join(pkg::safe_relative(path)?);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
                }
                fs::write(&target, text).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
            }
            Ok(())
        }
        Origin::Archive(path) => {
            let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let (_, entries) = pkg::decode_archive(&bytes)?;
            pkg::unpack_entries(&entries, destination)
        }
        Origin::Directory(path) => copy_tree(path, destination),
    }
}

fn copy_tree(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|e| format!("cannot create {}: {e}", destination.display()))?;
    for entry in fs::read_dir(source).map_err(|e| format!("cannot read {}: {e}", source.display()))?.flatten() {
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            if entry.file_name() != ".git" {
                copy_tree(&path, &target)?;
            }
        } else {
            fs::copy(&path, &target).map_err(|e| format!("cannot copy {}: {e}", path.display()))?;
        }
    }
    Ok(())
}
