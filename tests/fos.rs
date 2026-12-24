use std::path::PathBuf;
use std::process::Command;

#[test]
fn fos_abi_package_builds_as_a_freestanding_kernel() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/fos");
    let output = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fos-abi-smoke.elf");
    let canonical = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("packages/fos/src/lib.f");
    let installed = project.join("packages/fos/src/lib.f");
    assert_eq!(
        std::fs::read_to_string(canonical).unwrap(),
        std::fs::read_to_string(installed).unwrap(),
        "the example's installed package copy must match the workspace package"
    );
    let result = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["build", "--freestanding", "--boot", "multiboot", "src/main.f", "-o"])
        .arg(&output)
        .current_dir(&project)
        .output()
        .unwrap();

    assert!(
        result.status.success(),
        "FOS ABI example failed to compile:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.is_file(), "freestanding image was not written");
}
