use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn sandbox(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("profile-tests").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const PROGRAM: &str = "def inner($n $[number]) -> $[number] :: {
    $t = 0
    for $k in 0 to $n :: {
        $t += $k
    }
    return $t
}

def outer($n $[number]) -> $[number] :: {
    return inner($n) + inner($n * 2)
}

$r = outer(2000)
$s = outer(10)
";

#[test]
fn profile_reports_every_function_and_writes_folded_stacks() {
    let dir = sandbox("report");
    fs::write(dir.join("p.f"), PROGRAM).unwrap();
    let flame = dir.join("flame.txt");
    let run = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["run", "--profile", "--flame"])
        .arg(&flame)
        .arg(dir.join("p.f"))
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report = String::from_utf8_lossy(&run.stderr).into_owned();
    let row = |name: &str| report.lines().find(|line| line.starts_with(name)).unwrap_or_else(|| panic!("{name} missing in\n{report}")).to_string();
    assert!(row("inner").split_whitespace().nth(1) == Some("4"), "{report}");
    assert!(row("outer").split_whitespace().nth(1) == Some("2"), "{report}");
    let folded = fs::read_to_string(&flame).unwrap();
    assert!(folded.lines().any(|line| line.starts_with("<main>;outer;inner ")), "{folded}");
    for line in folded.lines() {
        let (path, count) = line.rsplit_once(' ').unwrap();
        assert!(!path.is_empty() && count.parse::<u64>().is_ok(), "{line}");
    }
}

#[test]
fn profiling_does_not_change_program_output() {
    let dir = sandbox("same");
    fs::write(
        dir.join("p.f"),
        "* put io from fabric\n$stdout $[io::Stdout] >> io::stdout()\ndef sq($x $[number]) -> $[number] :: {\n    return $x * $x\n}\nemit $stdout {\n    io::push(str::format(\"{}\\n\", sq(12)))\n}\n",
    )
    .unwrap();
    let fabric = env!("CARGO_BIN_EXE_fabric");
    let plain = Command::new(fabric).arg("run").arg(dir.join("p.f")).output().unwrap();
    let profiled = Command::new(fabric).args(["run", "--profile"]).arg(dir.join("p.f")).output().unwrap();
    assert_eq!(plain.stdout, profiled.stdout);
    assert_eq!(String::from_utf8_lossy(&plain.stdout), "144\n");
}
