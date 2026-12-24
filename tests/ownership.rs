use std::path::PathBuf;

use fabric::codec;
use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn sandbox() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ownership-tests");
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/hello.txt"), "hello").unwrap();
    dir
}

fn build(source: &str) -> Build {
    let mut map = SourceMap::new();
    compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new())
}

fn errors(build: &Build) -> Vec<&'static str> {
    build
        .diags
        .items()
        .iter()
        .filter(|item| item.severity == Severity::Error)
        .map(|item| item.code)
        .collect()
}

fn rejects(source: &str, code: &str) {
    let built = build(source);
    assert!(errors(&built).contains(&code), "expected {code} for:\n{source}\ngot {:#?}", built.diags.items());
}

fn accepts(source: &str) {
    let built = build(source);
    assert!(errors(&built).is_empty(), "unexpected errors for:\n{source}\n{:#?}", built.diags.items());
}

fn try_run(source: &str) -> Result<Machine, String> {
    let built = build(source);
    let program = built.program.as_ref().unwrap_or_else(|| panic!("{:#?}", built.diags.items()));
    let mut machine = Machine::new(sandbox(), Box::new(SharedBuf::new()));
    machine.run_main(program).map_err(|error| error.message)?;
    Ok(machine)
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

const OPEN: &str = "$dir $[fs::Dir] >> fs::open(->path:\"data\", ->write:true)\n";

#[test]
fn a_moved_value_cannot_be_used() {
    rejects("$a = 1\n$b = move $a\n$c = $a\n", "E0630");
    rejects("$a = 1\n$b = move $a\n$a++\n", "E0630");
    rejects("$a = 1\n$b = move $a\n$a += 1\n", "E0630");
    rejects("$a = 1\n$b = move $a\n$b = move $a\n", "E0630");
}

#[test]
fn assigning_again_restores_a_moved_variable() {
    accepts("$a = 1\n$b = move $a\n$a = 2\n$c = $a\n");
}

#[test]
fn a_value_moved_on_one_path_may_have_been_moved() {
    rejects("$a = 1\n$flag = true\nif $flag :: {\n    $b = move $a\n}\n$c = $a\n", "E0630");
    accepts("$a = 1\n$flag = true\nif $flag :: {\n    $b = move $a\n} else :: {\n    $b = move $a\n}\n$a = 5\n$c = $a\n");
}

#[test]
fn moving_inside_a_loop_is_caught_on_the_second_iteration() {
    rejects("$a = 1\n$n = 0\nwhile $n < 3 :: {\n    $b = move $a\n    $n++\n}\n", "E0630");
    accepts("$n = 0\nwhile $n < 3 :: {\n    $a = $n\n    $b = move $a\n    $n++\n}\n");
}

#[test]
fn capabilities_are_never_copied() {
    rejects(&format!("{OPEN}$other $[fs::Dir] >> $dir\n"), "E0631");
    accepts(&format!("{OPEN}$other $[fs::Dir] >> move $dir\n$x = fs::exists($other, \"hello.txt\")\n"));
    rejects(&format!("{OPEN}$other $[fs::Dir] >> move $dir\n$x = fs::exists($dir, \"hello.txt\")\n"), "E0630");
}

#[test]
fn returning_a_capability_requires_a_move() {
    rejects("def pass($d $[fs::Dir]) :: {\n    return $d\n}\n", "E0631");
}

#[test]
fn consuming_natives_require_move() {
    rejects(&format!("{OPEN}fs::close($dir)\n"), "E0632");
    accepts(&format!("{OPEN}fs::close(move $dir)\n"));
    rejects(&format!("{OPEN}$x = fs::read(move $dir, \"hello.txt\")\n"), "E0632");
}

#[test]
fn owned_parameters_take_ownership_at_the_call() {
    let definition = "def finish(move $d $[fs::Dir]) :: {\n    fs::close(move $d)\n}\n";
    rejects(&format!("{definition}{OPEN}finish($dir)\n"), "E0632");
    accepts(&format!("{definition}{OPEN}finish(move $dir)\n"));
    rejects(&format!("{definition}{OPEN}finish(move $dir)\n$x = fs::exists($dir, \"a\")\n"), "E0630");
}

#[test]
fn borrowed_parameters_reject_move() {
    let definition = "def peek($d $[fs::Dir]) :: {\n    return fs::exists($d, \"hello.txt\")\n}\n";
    rejects(&format!("{definition}{OPEN}$r = peek(move $dir)\n"), "E0632");
    accepts(&format!("{definition}{OPEN}$r = peek($dir)\n$s = peek($dir)\n"));
}

#[test]
fn a_function_cannot_move_what_it_does_not_own() {
    rejects("def eat($n $[number]) :: {\n    $m = move $n\n}\n", "E0633");
    rejects("$g = 1\ndef eat() :: {\n    $m = move $g\n}\n", "E0633");
    accepts("def eat(move $n $[number]) :: {\n    $m = move $n\n}\n");
    accepts("def eat() :: {\n    $local = 1\n    $m = move $local\n}\n");
}

#[test]
fn a_moved_capability_works_at_runtime() {
    let machine = try_run(&format!(
        "{OPEN}def finish(move $d $[fs::Dir]) :: {{\n    fs::write($d, \"out.txt\", \"done\")\n    fs::close(move $d)\n}}\nfinish(move $dir)\n$again $[fs::Dir] >> fs::open(->path:\"data\")\n$text = fs::read($again, \"out.txt\")\n"
    ))
    .unwrap();
    assert_eq!(global(&machine, "text"), Value::Text("done".into()));
}

#[test]
fn shared_borrows_freeze_the_variable() {
    rejects("$a = 1\nborrow $a {\n    $a = 2\n}\n", "E0501");
    rejects("$a = 1\nborrow $a {\n    $a++\n}\n", "E0501");
    rejects("$a = 1\nborrow $a {\n    $a += 2\n}\n", "E0501");
    accepts("$a = 1\nborrow $a {\n    $b = $a + 1\n}\n");
}

#[test]
fn loans_end_with_their_block() {
    accepts("$a = 1\nborrow $a {\n    $b = $a\n}\n$a = 2\n$a++\n");
}

#[test]
fn shared_loans_nest_and_exclusive_loans_do_not() {
    accepts("$a = 1\nborrow $a {\n    borrow $a {\n        $b = $a\n    }\n}\n");
    rejects("$a = 1\nborrow $a {\n    borrow $a exclusive {\n        $b = $a\n    }\n}\n", "E0504");
    rejects("$a = 1\nborrow $a exclusive {\n    borrow $a {\n        $b = $a\n    }\n}\n", "E0504");
    rejects("$a = 1\nborrow $a exclusive {\n    borrow $a exclusive {\n        $b = $a\n    }\n}\n", "E0504");
}

#[test]
fn the_exclusive_borrower_may_write() {
    accepts("$a = 1\nborrow $a exclusive {\n    $a = 2\n    $a++\n}\n");
    rejects("$a = 1\nborrow $a exclusive {\n    borrow $a {\n        $a = 3\n    }\n}\n", "E0504");
}

#[test]
fn borrowed_variables_cannot_be_moved() {
    rejects("$a = 1\nborrow $a {\n    $b = move $a\n}\n", "E0505");
    rejects("$a = 1\nborrow $a exclusive {\n    $b = move $a\n}\n", "E0505");
    rejects(&format!("{OPEN}borrow $dir {{\n    fs::close(move $dir)\n}}\n"), "E0505");
}

#[test]
fn borrowed_capabilities_remain_usable() {
    accepts(&format!("{OPEN}borrow $dir {{\n    $x = fs::exists($dir, \"hello.txt\")\n}}\nfs::close(move $dir)\n"));
}

#[test]
fn borrow_targets_must_be_live_variables() {
    rejects("borrow $missing {\n    $x = 1\n}\n", "E0201");
    rejects("$a = 1\n$b = move $a\nborrow $a {\n    $x = 1\n}\n", "E0630");
    rejects("borrow $now {\n    $x = 1\n}\n", "E0211");
}

#[test]
fn tasks_cannot_conflict_with_a_live_loan() {
    let writer = "$n = 0\ndef bump() :: {\n    %sync : yield(1)\n    $n = $n + 1\n}\n";
    let reader = "$n = 0\n$seen = 0\ndef look() :: {\n    %sync : yield(1)\n    $seen = $n\n}\n";
    rejects(&format!("{writer}borrow $n {{\n    %task : bump()\n}}\n"), "E0506");
    rejects(&format!("{reader}borrow $n exclusive {{\n    %task : look()\n}}\n"), "E0506");
    accepts(&format!("{reader}borrow $n {{\n    %task : look()\n}}\n"));
    accepts(&format!("{writer}%task : bump()\n"));
}

#[test]
fn conflicts_follow_calls_transitively() {
    let source = "$n = 0\ndef inner() :: {\n    $n = $n + 1\n}\ndef outer() :: {\n    inner()\n}\nborrow $n {\n    outer()\n}\n";
    rejects(source, "E0506");
    accepts("$n = 0\ndef inner() :: {\n    $n = $n + 1\n}\ndef outer() :: {\n    inner()\n}\nouter()\n");
    accepts("$n = 0\ndef peek() :: {\n    return $n\n}\nborrow $n {\n    $x = peek()\n}\nborrow $n exclusive {\n    $y = peek()\n}\n");
}

#[test]
fn a_task_started_earlier_cannot_touch_an_exclusive_loan_at_runtime() {
    let source = "$shared = 1\n$seen = 0\ndef peek() :: {\n    %sync : yield(1)\n    $seen = $shared\n}\n%task : peek()\nborrow $shared exclusive {\n    %sched : dispatch()\n}\n";
    let error = try_run(source).err().expect("the task must be refused");
    assert!(error.contains("exclusively borrowed by another task"), "{error}");
}

#[test]
fn a_task_started_earlier_cannot_write_under_a_shared_loan_at_runtime() {
    let source = "$n = 0\ndef bump() :: {\n    %sync : yield(1)\n    $n = $n + 1\n}\n%task : bump()\nborrow $n {\n    %sched : dispatch()\n}\n";
    let error = try_run(source).err().expect("the task must be refused");
    assert!(error.contains("while it is borrowed"), "{error}");
}

#[test]
fn the_runtime_releases_loans_when_a_block_ends() {
    let machine = try_run("$a = 1\nborrow $a {\n    $b = $a\n}\n$a = 5\nborrow $a exclusive {\n    $a = 6\n}\n$a = 7\n").unwrap();
    assert_eq!(global(&machine, "a"), Value::Num(7.0));
}

#[test]
fn returning_from_inside_a_borrow_releases_the_loan() {
    let machine = try_run("$total = 10\ndef read() :: {\n    borrow $total {\n        return $total\n    }\n}\n$got = read()\n$total = 20\n$after = $total\n").unwrap();
    assert_eq!(global(&machine, "got"), Value::Num(10.0));
    assert_eq!(global(&machine, "after"), Value::Num(20.0));
}

#[test]
fn a_runtime_error_inside_a_borrow_releases_the_loan() {
    let built = build("$a = 1\n$z = 0\nborrow $a {\n    $b = $a // $z\n}\n");
    let program = built.program.as_ref().unwrap_or_else(|| panic!("{:#?}", built.diags.items()));
    let mut machine = Machine::new(sandbox(), Box::new(SharedBuf::new()));
    assert!(machine.run_main(program).is_err());
    assert_eq!(machine.globals.get("a").unwrap().loan.shared, 0);
}

#[test]
fn moved_slots_are_refused_by_the_runtime_too() {
    let machine = try_run("$a = 1\n$b = move $a\n$a = 9\n$c = $a\n").unwrap();
    assert_eq!(global(&machine, "b"), Value::Num(1.0));
    assert_eq!(global(&machine, "c"), Value::Num(9.0));
}

#[test]
fn the_legacy_borrow_syntax_still_works_and_conflicts_with_blocks() {
    accepts("$a = 1\n%task : $a >t, 1\n$b = $a\n%sched : $a <t, 0\n$a = 2\n");
    rejects("$a = 1\n%task : $a >t, 1\nborrow $a exclusive {\n    $b = $a\n}\n", "E0504");
    rejects("$a = 1\n%task : $a >t, 1\n$a = 2\n", "E0501");
}

#[test]
fn borrow_and_move_survive_bytecode_encoding() {
    let source = format!("{OPEN}borrow $dir {{\n    $x = fs::exists($dir, \"hello.txt\")\n}}\nborrow $x exclusive {{\n    $y = $x\n}}\nfs::close(move $dir)\n");
    let built = build(&source);
    assert!(errors(&built).is_empty(), "{:#?}", built.diags.items());
    let program = built.program.as_ref().unwrap();
    let image = codec::decode(&codec::encode(program, None)).unwrap();
    let mut machine = Machine::new(sandbox(), Box::new(SharedBuf::new()));
    machine.run_main(&image.program).unwrap();
    assert_eq!(global(&machine, "y"), Value::Bool(true));
}

#[test]
fn move_and_borrow_remain_usable_as_names() {
    accepts(&format!("{OPEN}fs::write($dir, \"a.txt\", \"x\")\nfs::move($dir, \"a.txt\", \"b.txt\")\n"));
}
