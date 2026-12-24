use std::path::PathBuf;
use std::process::Command;

#[test]
fn fos_runtime_bundle_matches_its_modules_and_compiles_freestanding() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let package = workspace.join("packages/fos");
    let source_dir = package.join("src");
    let modules = [
        "lib.f",
        "mem.f",
        "str.f",
        "fmt.f",
        "wm.f",
        "input.f",
        "apps.f",
        "core.f",
        "platform.f",
        "gfx.f",
        "png.f",
        "views.f",
        "desktop.f",
    ];
    let expected = modules
        .iter()
        .map(|name| std::fs::read_to_string(source_dir.join(name)).unwrap())
        .collect::<Vec<_>>()
        .join("\n\n")
        + "\n";
    assert_eq!(
        expected,
        std::fs::read_to_string(source_dir.join("runtime.f")).unwrap(),
        "runtime.f must stay synchronized with its individual modules"
    );

    let output = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fos-runtime.o");
    let result = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["build", "--freestanding", "--no-entry", "--emit", "obj", "src/runtime.f", "-o"])
        .arg(&output)
        .current_dir(&package)
        .output()
        .unwrap();

    assert!(
        result.status.success(),
        "FOS runtime failed to compile:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.is_file(), "FOS runtime object was not written");
}
