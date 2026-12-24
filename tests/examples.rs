use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn embers() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/embers")
}

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_fabric")).args(args).current_dir(embers()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn embers_is_deterministic_on_the_vm_and_natively() {
    let vm = run(&["run", "--headless"]);
    assert!(vm.contains("frames 600") && vm.contains("audio frames 441000"), "{vm}");
    assert_eq!(vm, run(&["run", "--headless"]));
    #[cfg(feature = "jit")]
    assert_eq!(vm, run(&["run", "--headless", "--native"]));
}

#[test]
fn embers_bundles_into_one_executable_that_plays_the_same_game() {
    let expected = run(&["run", "--headless"]);
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("embers-bundle");
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).unwrap();
    let exe = out.join("embers");
    run(&["bundle", "--headless", "-o", exe.to_str().unwrap()]);
    let output = Command::new(&exe).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}
