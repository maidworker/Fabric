use std::io::Cursor;

use fabric::debug::Session;
use fabric::diag::Severity;
use fabric::driver::{compile, Source};
use fabric::span::SourceMap;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

const SOURCE: &str = "$total = 0

def square($n $[number]) -> $[number] :: {
    $lin_r = $n * $n
    return $lin_r
}

for $i in 1 to 4 :: {
    $total += square($i)
}
$done = $total
";

fn session(commands: &str, breaks: &[&str]) -> (String, Result<(), String>, f64) {
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("t.f", SOURCE)], None, &Linked::new());
    assert!(build.diags.items().iter().all(|item| item.severity != Severity::Error));
    let program = build.program.as_ref().unwrap();
    let buffer = SharedBuf::new();
    let mut session = Session::new(map.clone(), Box::new(Cursor::new(commands.to_string())), Box::new(buffer.clone()));
    for spec in breaks {
        session.add_break(spec).unwrap();
    }
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(buffer.clone()));
    machine.debugger = Some(Box::new(session));
    let result = machine.run_main(program).map_err(|error| error.message);
    let done = match machine.globals.get("done").map(|slot| slot.value.clone()) {
        Some(fabric::value::Value::Num(n)) => n,
        _ => -1.0,
    };
    (buffer.contents(), result, done)
}

#[test]
fn breakpoints_stop_inside_functions_and_show_locals_and_the_stack() {
    let (text, result, done) = session("b 4\nc\nlocals\nbt\np $n\nc\np n\nq\n", &[]);
    assert!(result.is_err(), "quitting stops the program");
    assert!(text.contains("t.f:1:10  in <main>"), "{text}");
    assert!(text.contains("t.f:4:14  in square"), "{text}");
    assert!(text.contains("$n = 1"), "{text}");
    assert!(text.contains("#0 square"), "{text}");
    assert!(text.contains("#1 <main>"), "{text}");
    assert!(text.contains("$n = 2"), "{text}");
    assert_eq!(done, -1.0);
}

#[test]
fn step_next_and_finish_move_by_line_and_depth() {
    let (text, _, _) = session("n\nn\ns\ns\nf\nq\n", &[]);
    let stops: Vec<&str> = text.lines().filter(|line| line.contains("  in ")).collect();
    assert!(stops[0].contains("t.f:1") && stops[0].ends_with("<main>"), "{stops:?}");
    assert!(stops[1].contains("t.f:8"), "{stops:?}");
    assert!(stops[2].contains("t.f:9"), "{stops:?}");
    assert!(stops[3].ends_with("in square"), "{stops:?}");
    assert!(stops[4].ends_with("in square"), "{stops:?}");
    assert!(stops[5].ends_with("<main>") && stops[5].contains("t.f:9"), "{stops:?}");
}

#[test]
fn next_steps_over_calls() {
    let (text, _, _) = session("n\nn\nn\nq\n", &[]);
    assert!(!text.contains("in square"), "{text}");
}

#[test]
fn end_of_input_runs_the_program_to_completion() {
    let (text, result, done) = session("s\n", &[]);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(done, 14.0);
    assert!(text.contains("end of input: continuing"), "{text}");
}

#[test]
fn preset_breakpoints_and_deleting_them_work() {
    let (text, result, done) = session("c\nbreaks\ndelete 4\nc\n", &["4"]);
    assert!(result.is_ok());
    assert_eq!(done, 14.0);
    assert!(text.contains("t.f:4:14  in square"), "{text}");
    assert!(text.contains("breakpoint deleted"), "{text}");
    assert_eq!(text.matches("in square").count(), 1, "{text}");
}

#[test]
fn bad_breakpoints_and_unknown_commands_are_reported() {
    let (text, _, _) = session("b nope\nb 0\nfrobnicate\np $missing\nq\n", &[]);
    assert!(text.contains("`nope` is not a line number"), "{text}");
    assert!(text.contains("lines start at 1"), "{text}");
    assert!(text.contains("unknown command `frobnicate`"), "{text}");
    assert!(text.contains("$missing does not exist here"), "{text}");
}
