use std::path::PathBuf;

use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn build(source: &str) -> Build {
    let mut map = SourceMap::new();
    compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new())
}

fn codes(build: &Build) -> Vec<&'static str> {
    build.diags.items().iter().filter(|item| item.severity == Severity::Error).map(|item| item.code).collect()
}

fn run(source: &str) -> Machine {
    let built = build(source);
    let program = built.program.as_ref().unwrap_or_else(|| panic!("{source}\n{:#?}", built.diags.items()));
    let mut machine = Machine::new(PathBuf::from(env!("CARGO_TARGET_TMPDIR")), Box::new(SharedBuf::new()));
    machine.run_main(program).unwrap_or_else(|error| panic!("{source}\n{}", error.message));
    machine
}

fn num(machine: &Machine, name: &str) -> f64 {
    match machine.globals.get(name).unwrap_or_else(|| panic!("no ${name}")).value {
        Value::Num(n) => n,
        ref other => panic!("${name} is {other:?}"),
    }
}

#[test]
fn counts_up_with_an_exclusive_stop() {
    let m = run("$sum = 0\nfor $i in 0 to 5 :: {\n    $sum += $i\n}\n");
    assert_eq!(num(&m, "sum"), 10.0);
    assert_eq!(num(&m, "i"), 5.0);
}

#[test]
fn an_empty_range_never_runs_the_body() {
    let m = run("$runs = 0\nfor $i in 5 to 5 :: {\n    $runs += 1\n}\nfor $j in 7 to 2 :: {\n    $runs += 1\n}\n");
    assert_eq!(num(&m, "runs"), 0.0);
    assert_eq!(num(&m, "i"), 5.0);
    assert_eq!(num(&m, "j"), 7.0);
}

#[test]
fn a_negative_literal_step_counts_down_and_stays_exclusive() {
    let m = run("$sum = 0\n$runs = 0\nfor $i in 10 to 0 step 0 - 3 :: {\n    $sum += $i\n    $runs += 1\n}\n");
    assert_eq!(num(&m, "sum"), 22.0);
    assert_eq!(num(&m, "runs"), 4.0);
}

#[test]
fn a_unary_minus_step_is_recognized_as_a_literal() {
    let m = run("$runs = 0\nfor $i in 3 to 0 step -1 :: {\n    $runs += 1\n}\n");
    assert_eq!(num(&m, "runs"), 3.0);
}

#[test]
fn fractional_steps_work() {
    let m = run("$runs = 0\nfor $t in 0 to 1 step 0.25 :: {\n    $runs += 1\n}\n");
    assert_eq!(num(&m, "runs"), 4.0);
}

#[test]
fn a_computed_step_picks_its_direction_at_run_time() {
    let m = run(
        "$up = 2\n$down = 0 - 2\n$ups = 0\n$downs = 0\n\
         for $a in 0 to 9 step $up :: {\n    $ups += 1\n}\n\
         for $b in 9 to 0 step $down :: {\n    $downs += 1\n}\n",
    );
    assert_eq!(num(&m, "ups"), 5.0);
    assert_eq!(num(&m, "downs"), 5.0);
}

#[test]
fn a_computed_step_of_zero_runs_nothing_instead_of_hanging() {
    let m = run("$zero = 0\n$runs = 0\nfor $i in 0 to 10 step $zero :: {\n    $runs += 1\n}\n");
    assert_eq!(num(&m, "runs"), 0.0);
}

#[test]
fn the_stop_and_step_are_evaluated_once() {
    let m = run(
        "$calls = 0\ndef limit() -> $[number] :: {\n    $calls += 1\n    return 4\n}\n\
         $runs = 0\nfor $i in 0 to limit() :: {\n    $runs += 1\n}\n",
    );
    assert_eq!(num(&m, "runs"), 4.0);
    assert_eq!(num(&m, "calls"), 1.0);
}

#[test]
fn the_start_and_stop_are_full_expressions() {
    let m = run("$n = 6\n$sum = 0\nfor $i in $n - 4 to $n * 2 :: {\n    $sum += $i\n}\n");
    assert_eq!(num(&m, "sum"), 2.0 + 3.0 + 4.0 + 5.0 + 6.0 + 7.0 + 8.0 + 9.0 + 10.0 + 11.0);
}

#[test]
fn loops_nest_and_work_inside_functions() {
    let m = run(
        "def cells($w $[number], $h $[number]) -> $[number] :: {\n    $count = 0\n    for $row in 0 to $h :: {\n        for $col in 0 to $w :: {\n            $count += 1\n        }\n    }\n    return $count\n}\n\
         $total = cells(7, 5)\n",
    );
    assert_eq!(num(&m, "total"), 35.0);
}

#[test]
fn two_loops_in_one_function_do_not_share_hidden_state() {
    let m = run(
        "def go($a $[number], $b $[number]) -> $[number] :: {\n    $sum = 0\n    for $i in 0 to $a :: {\n        $sum += 1\n    }\n    for $j in 0 to $b :: {\n        $sum += 10\n    }\n    return $sum\n}\n$r = go(3, 2)\n",
    );
    assert_eq!(num(&m, "r"), 23.0);
}

#[test]
fn the_body_may_change_the_loop_variable() {
    let m = run("$runs = 0\nfor $i in 0 to 10 :: {\n    $runs += 1\n    $i += 4\n}\n");
    assert_eq!(num(&m, "runs"), 2.0);
}

#[test]
fn a_zero_literal_step_is_a_compile_error() {
    assert!(codes(&build("for $i in 0 to 5 step 0 :: {\n    $x = 1\n}\n")).contains(&"E0114"));
}

#[test]
fn malformed_headers_are_reported() {
    assert!(codes(&build("for $i in 0 5 :: {\n    $x = 1\n}\n")).contains(&"E0101"));
    assert!(codes(&build("for $i in 0 to 5 {\n    $x = 1\n}\n")).iter().any(|code| code.starts_with("E01")));
    assert!(!codes(&build("for $i in 0 to 5 :: {\n    $x = 1\n")).is_empty());
}

#[test]
fn the_loop_variable_keeps_its_type_rules() {
    assert!(codes(&build("$i $[string] = \"text\"\nfor $i in 0 to 3 :: {\n    $x = 1\n}\n")).contains(&"E0302"));
    assert!(codes(&build("for $i in 0 to \"ten\" :: {\n    $x = 1\n}\n")).iter().any(|code| code.starts_with("E03")));
}

#[test]
fn for_stays_usable_as_an_ordinary_word_when_it_is_not_a_loop() {
    assert!(codes(&build("$for = 1\n$x = $for + 1\n")).is_empty());
}
