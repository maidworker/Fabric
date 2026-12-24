use std::collections::BTreeMap;
use std::rc::Rc;

use fabric::bytecode::{Function, Op, Program};
use fabric::codec;
use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::eng::Event;
use fabric::natives::Native;
use fabric::span::{SourceMap, Span};
use fabric::value::Value;
use fabric::verify::{verify, Linked};
use fabric::vm::{Machine, SharedBuf};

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

fn run(source: &str) -> Machine {
    let build = build(source);
    let program = build.program.as_ref().unwrap_or_else(|| panic!("{:#?}", build.diags.items()));
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(program).unwrap();
    machine
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

fn function(name: &str, code: Vec<Op>) -> Function {
    let spans = vec![Span::default(); code.len()];
    Function { name: name.into(), params: Vec::new(), ret: None, yields: false, code, spans, attrs: Vec::new() }
}

fn program(main: Vec<Op>, others: Vec<Function>) -> Program {
    let functions: BTreeMap<_, _> = others.into_iter().map(|f| (f.name.clone(), Rc::new(f))).collect();
    Program { main: Rc::new(function("<main>", main)), functions }
}

fn verifier_codes(program: &Program) -> Vec<&'static str> {
    match verify(program, &Linked::new()) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.iter().map(|e| e.code).collect(),
    }
}

fn nil_return() -> [Op; 2] {
    [Op::Const(Value::Nil), Op::Return]
}

#[test]
fn reordered_arguments_lower_to_a_permutation() {
    let build = build("def take($a, $b) :: {\n    return $a - $b\n}\n$r = take(->b:1, ->a:10)\n");
    let listing = fabric::bytecode::listing(None, build.program.as_ref().unwrap());
    assert!(listing.contains("permute [1 0]"), "{listing}");
}

#[test]
fn positional_calls_emit_no_permutation() {
    let build = build("def take($a, $b) :: {\n    return $a - $b\n}\n$r = take(10, 1)\n$s = take(->a:10, ->b:1)\n");
    let listing = fabric::bytecode::listing(None, build.program.as_ref().unwrap());
    assert!(!listing.contains("permute"), "{listing}");
}

#[test]
fn defaults_are_materialised_at_the_call_site() {
    let machine = run("def f($a $[number], $b $[number] = 5, $c $[string] = \"z\") :: {\n    return $a + $b\n}\n$r = f(->a:1)\n$s = f(1, 2)\n");
    assert_eq!(global(&machine, "r"), Value::Num(6.0));
    assert_eq!(global(&machine, "s"), Value::Num(3.0));
}

#[test]
fn labeled_task_spawns_reorder_too() {
    let machine = run(
        "$out = 0\ndef worker($a $[number], $b $[number]) :: {\n    %sync : yield(1)\n    $out = $a * 10 + $b\n}\n%task : worker(->b:2, ->a:1)\n%sched : dispatch()\n",
    );
    assert_eq!(global(&machine, "out"), Value::Num(12.0));
}

#[test]
fn unknown_label_suggests_the_closest_name() {
    let build = build("$w = ink::open(->titl:\"x\")\n");
    let item = build.diags.items().iter().find(|i| i.code == "E0409").unwrap();
    assert!(item.suggestions.iter().any(|s| s.message.contains("similar name exists: `->title`")), "{:?}", item.suggestions);
}

#[test]
fn missing_arguments_are_reported_once_each() {
    let build = build("def f($a, $b, $c) :: {\n    return $a\n}\n$x = f(->a:1)\n");
    assert_eq!(errors(&build), vec!["E0411", "E0411"]);
}

#[test]
fn verifier_rejects_an_invalid_permutation() {
    let mut main = vec![Op::Const(Value::Num(1.0)), Op::Const(Value::Num(2.0)), Op::Permute(vec![0, 0]), Op::Pop, Op::Pop];
    main.extend(nil_return());
    assert!(verifier_codes(&program(main, Vec::new())).contains(&"V0019"));
}

#[test]
fn verifier_rejects_a_permutation_wider_than_the_stack() {
    let mut main = vec![Op::Const(Value::Num(1.0)), Op::Permute(vec![1, 0])];
    main.extend(nil_return());
    assert!(verifier_codes(&program(main, Vec::new())).contains(&"V0013"));
}

#[test]
fn verifier_rejects_drawing_outside_an_emit_scope() {
    let clear = Native::lookup("brew::clear").unwrap();
    let mut main = vec![Op::Const(Value::Num(0.0)), Op::Const(Value::Num(255.0)), Op::CallNative(clear, 2), Op::Pop];
    main.extend(nil_return());
    assert!(verifier_codes(&program(main, Vec::new())).contains(&"V0020"));
}

#[test]
fn verifier_rejects_scheduler_natives_outside_main() {
    let tick = Native::lookup("react::tick").unwrap();
    let mut body = vec![Op::Const(Value::Num(16.0)), Op::Const(Value::Bool(true)), Op::CallNative(tick, 2)];
    body.extend([Op::Return]);
    assert!(verifier_codes(&program(nil_return().to_vec(), vec![function("helper", body)])).contains(&"V0021"));
}

#[test]
fn verifier_rejects_wrong_native_arity() {
    let open = Native::lookup("ink::open").unwrap();
    let mut main = vec![Op::Const(Value::Text("t".into())), Op::CallNative(open, 1), Op::Pop];
    main.extend(nil_return());
    assert!(verifier_codes(&program(main, Vec::new())).contains(&"V0007"));
}

#[test]
fn codec_round_trips_permutations_and_behaves_identically() {
    let source = "def take($a, $b) :: {\n    return $a - $b\n}\n$r = take(->b:1, ->a:10)\n";
    let build = build(source);
    let original = build.program.as_ref().unwrap();
    let image = codec::decode(&codec::encode(original, None)).unwrap();
    assert_eq!(
        fabric::bytecode::listing(None, &image.program),
        fabric::bytecode::listing(None, original)
    );
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(&image.program).unwrap();
    assert_eq!(global(&machine, "r"), Value::Num(9.0));
}

#[test]
fn vm_rejects_native_arguments_of_the_wrong_type() {
    let open = Native::lookup("ink::open").unwrap();
    let mut main = vec![
        Op::Const(Value::Num(1.0)),
        Op::Const(Value::Num(10.0)),
        Op::Const(Value::Num(10.0)),
        Op::Const(Value::Bool(true)),
        Op::CallNative(open, 4),
        Op::Pop,
    ];
    main.extend(nil_return());
    let image = program(main, Vec::new());
    assert!(verifier_codes(&image).is_empty());
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    let error = machine.run_main(&image).unwrap_err();
    assert!(error.message.contains("`title` must be string"), "{}", error.message);
}

#[test]
fn host_events_reach_programs_through_the_machine() {
    let source = "$d $[ink::Window] >> ink::open(->title:\"t\", ->width:4, ->height:4)\n$n = 0\nreact::tick()\nwhile eng::next(->window:$d) :: {\n    $n++\n}\n";
    let machine = run(source);
    assert_eq!(global(&machine, "n"), Value::Num(1.0));
}

#[test]
fn rust_hosts_can_inject_events_into_a_running_world() {
    let build = build("$d $[ink::Window] >> ink::open(->title:\"t\")\n");
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(build.program.as_ref().unwrap()).unwrap();
    machine.world.post_event(Event::Suspended).unwrap();
    assert_eq!(machine.world.poll().unwrap(), 2);
}
