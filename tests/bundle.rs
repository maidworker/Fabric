use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn sandbox(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bundle-tests").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const PROGRAM: &str = r#"* put io from fabric

$stdout $[io::Stdout] >> io::stdout()
$count = host::arg_count()

emit $stdout {
    io::push(str::format("args {}\n", $count))
    io::push(str::format("answer {}\n", 6 * 7))
}
"#;

#[test]
fn bundled_programs_run_without_the_fabric_cli_and_receive_arguments() {
    let dir = sandbox("run");
    fs::write(dir.join("main.f"), PROGRAM).unwrap();
    let fabric = env!("CARGO_BIN_EXE_fabric");
    let output = dir.join("app");
    let made = Command::new(fabric).arg("bundle").arg(dir.join("main.f")).arg("-o").arg(&output).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));

    let run = Command::new(&output).args(["one", "two"]).output().unwrap();
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(text.contains("answer 42"), "{text}");
    assert!(text.contains("args 2"), "{text}");
}

#[test]
fn bundling_a_bundle_replaces_the_program_instead_of_stacking_it() {
    let dir = sandbox("rebundle");
    fs::write(dir.join("main.f"), PROGRAM).unwrap();
    let fabric = env!("CARGO_BIN_EXE_fabric");
    let first = dir.join("first");
    assert!(Command::new(fabric).arg("bundle").arg(dir.join("main.f")).arg("-o").arg(&first).status().unwrap().success());
    fs::write(dir.join("other.f"), PROGRAM.replace("6 * 7", "7 * 7")).unwrap();
    let again = dir.join("second");
    let made = Command::new(fabric).arg("bundle").arg(dir.join("other.f")).arg("-o").arg(&again).output().unwrap();
    assert!(made.status.success());
    let run = Command::new(&again).output().unwrap();
    assert!(String::from_utf8_lossy(&run.stdout).contains("answer 49"));
    let sizes = (fs::metadata(&first).unwrap().len() as i64 - fs::metadata(&again).unwrap().len() as i64).abs();
    assert!(sizes < 1024, "second bundle must not carry the first program");
}

#[test]
fn failures_inside_a_bundle_report_the_source_line_and_exit_nonzero() {
    let dir = sandbox("fail");
    fs::write(dir.join("main.f"), "$a = host::arg_count()\n$b = 1 / $a\n").unwrap();
    let fabric = env!("CARGO_BIN_EXE_fabric");
    let output = dir.join("broken");
    assert!(Command::new(fabric).arg("bundle").arg(dir.join("main.f")).arg("-o").arg(&output).status().unwrap().success());
    let run = Command::new(&output).output().unwrap();
    assert!(!run.status.success());
    let error = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(error.contains("division") || error.contains("zero"), "{error}");
    assert!(error.contains("1 / $a"), "{error}");
}
