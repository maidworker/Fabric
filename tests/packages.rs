use std::fs;
use std::path::{Path, PathBuf};

fn sandbox(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("package-tests").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fpm(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    fabric::fpm::execute(&args, cwd).map_err(|fail| fail.message)
}

fn project(name: &str) -> PathBuf {
    let dir = sandbox(name);
    fpm(&dir, &["new", "demo"]).unwrap();
    dir.join("demo")
}

fn publish(root: &Path, name: &str, version: &str, dependencies: &[(&str, &str)]) {
    let dir = root.join("registry").join(format!("{name}-{version}"));
    fs::create_dir_all(dir.join("src")).unwrap();
    let mut manifest = format!("name = \"{name}\"\nversion = \"{version}\"\nentry = \"src/lib.f\"\n\n[dependencies]\n");
    for (dependency, requirement) in dependencies {
        manifest.push_str(&format!("{dependency} = \"{requirement}\"\n"));
    }
    fs::write(dir.join("Fabric.toml"), manifest).unwrap();
    fs::write(dir.join("src/lib.f"), format!("^ {name} {version}\ndef {name}_version() -> $[string] :: {{\n    return \"{version}\"\n}}\n")).unwrap();
}

fn lock(root: &Path) -> String {
    fs::read_to_string(root.join("Fabric.lock")).unwrap()
}

fn manifest(root: &Path) -> String {
    fs::read_to_string(root.join("Fabric.toml")).unwrap()
}

#[test]
fn bundled_packages_install_offline_and_lock_their_versions() {
    let root = project("bundled");
    let listing = fpm(&root, &["available"]).unwrap();
    assert!(listing.contains("linear 0.2.0"), "{listing}");
    assert!(listing.contains("glyphs"), "{listing}");
    fpm(&root, &["install", "linear"]).unwrap();
    assert!(root.join("packages/linear/src/lib.f").is_file());
    assert!(manifest(&root).contains("linear = \"^0.2.0\""), "{}", manifest(&root));
    assert!(lock(&root).contains("source = \"registry:linear@0.2.0\""), "{}", lock(&root));
    fpm(&root, &["verify"]).unwrap();
    let out = fpm(&root, &["install", "linear@^0.2"]).unwrap_err();
    assert!(out.contains("already"), "{out}");
}

#[test]
fn ranges_pick_the_highest_match_and_the_lockfile_pins_it() {
    let root = project("ranges");
    publish(&root, "shape", "1.0.0", &[]);
    publish(&root, "shape", "1.2.0", &[]);
    publish(&root, "shape", "1.3.0-beta.1", &[]);
    publish(&root, "shape", "2.0.0", &[]);
    let listing = fpm(&root, &["available", "shape"]).unwrap();
    assert!(listing.contains("2.0.0") && listing.contains("1.2.0") && listing.contains("1.0.0"), "{listing}");
    fpm(&root, &["install", "shape@^1"]).unwrap();
    assert!(lock(&root).contains("registry:shape@1.2.0"), "{}", lock(&root));
    assert!(manifest(&root).contains("shape = \"^1\""));

    publish(&root, "shape", "1.4.0", &[]);
    fs::remove_dir_all(root.join("packages")).unwrap();
    fpm(&root, &["install"]).unwrap();
    assert!(lock(&root).contains("registry:shape@1.2.0"), "locked version must be preferred");
    assert!(fs::read_to_string(root.join("packages/shape/Fabric.toml")).unwrap().contains("1.2.0"));

    let out = fpm(&root, &["update"]).unwrap();
    assert!(out.contains("Upgraded shape 1.2.0 -> 1.4.0"), "{out}");
    assert!(lock(&root).contains("registry:shape@1.4.0"), "{}", lock(&root));
    fpm(&root, &["verify"]).unwrap();
}

#[test]
fn transitive_requirements_resolve_and_are_recorded() {
    let root = project("transitive");
    publish(&root, "shape", "1.0.0", &[]);
    publish(&root, "shape", "1.1.0", &[]);
    publish(&root, "paint", "1.0.0", &[("shape", "~1.0")]);
    fpm(&root, &["install", "paint"]).unwrap();
    let text = lock(&root);
    assert!(text.contains("registry:shape@1.0.0"), "tilde must keep shape at 1.0.x: {text}");
    assert!(text.contains("dependencies = [\"shape@1.0.0\"]"), "{text}");
    fpm(&root, &["verify"]).unwrap();
    let tree = fpm(&root, &["tree"]).unwrap();
    assert!(tree.contains("shape"), "{tree}");
}

#[test]
fn conflicting_requirements_are_reported() {
    let root = project("conflict");
    publish(&root, "shape", "1.0.0", &[]);
    publish(&root, "shape", "2.0.0", &[]);
    publish(&root, "paint", "1.0.0", &[("shape", "^1.0")]);
    fpm(&root, &["install", "shape@^2"]).unwrap();
    let error = fpm(&root, &["install", "paint"]).unwrap_err();
    assert!(error.contains("shape") && error.contains("2.0.0"), "{error}");
    assert!(!root.join("packages/paint").exists(), "a failed install must leave nothing behind");

    let missing = fpm(&root, &["install", "shape@^9"]).unwrap_err();
    assert!(missing.contains("already"), "{missing}");
    let nothing = fpm(&root, &["install", "ghost"]).unwrap_err();
    assert!(nothing.contains("no package named 'ghost'"), "{nothing}");
}

#[test]
fn verify_flags_a_manifest_that_no_longer_matches_what_is_installed() {
    let root = project("drift");
    publish(&root, "shape", "1.0.0", &[]);
    fpm(&root, &["install", "shape@^1"]).unwrap();
    let edited = manifest(&root).replace("shape = \"^1\"", "shape = \"^2\"");
    fs::write(root.join("Fabric.toml"), edited).unwrap();
    let error = fpm(&root, &["verify"]).unwrap_err();
    assert!(error.contains("needs 'shape'"), "{error}");
}

#[test]
fn installed_registry_packages_are_importable() {
    let root = project("usable");
    fpm(&root, &["install", "linear"]).unwrap();
    fs::write(
        root.join("src/main.f"),
        "$out $[raw::Block] >> raw::alloc(->bytes:24)\nlinear::vec3_set($out, 1, 2, 3)\n",
    )
    .unwrap();
    let main = root.join("src/main.f").to_string_lossy().into_owned();
    assert_eq!(fabric::cli::main_with(vec!["check".to_string(), main]), 0);
}
