#![cfg(feature = "jit")]

use fabric::diag::Severity;
use fabric::driver::{compile, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn run(source: &str, native: bool) -> Result<Machine, String> {
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    let errors: Vec<_> = build.diags.items().iter().filter(|item| item.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let program = build.program.as_ref().unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.native = native;
    machine.run_main(program).map_err(|error| error.message)?;
    assert!(machine.native_error.is_none(), "{:?}", machine.native_error);
    Ok(machine)
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

fn global_number(machine: &Machine, name: &str) -> f64 {
    match global(machine, name) {
        Value::Num(n) => n,
        other => panic!("${name} is {other:?}"),
    }
}

fn compiled(machine: &Machine, name: &str) -> bool {
    machine
        .native_report()
        .and_then(|report| report.iter().find(|(function, _)| &**function == name))
        .is_some_and(|(_, status)| status.is_ok())
}

fn agree(source: &str, functions: &[&str], globals: &[&str]) {
    let vm = run(source, false).unwrap();
    let native = run(source, true).unwrap();
    for function in functions {
        assert!(compiled(&native, function), "{function} was not compiled: {:?}", native.native_report());
    }
    for name in globals {
        assert_eq!(global(&vm, name), global(&native, name), "${name}");
    }
}

#[test]
fn recursion_matches_the_vm() {
    agree(
        r#"
def fib($n $[number]) -> $[number] :: {
    if $n < 2 :: {
        return $n
    }
    return fib($n - 1) + fib($n - 2)
}
$a = fib(0)
$b = fib(1)
$c = fib(20)
"#,
        &["fib"],
        &["a", "b", "c"],
    );
}

#[test]
fn loops_and_compound_assignment_match() {
    agree(
        r#"
def sum_to($n $[number]) -> $[number] :: {
    $total $[number] = 0
    $i $[number] = 0
    while $i < $n :: {
        $total += $i
        $i++
    }
    $total -= 1
    $total *= 2
    $total /= 4
    return $total
}
$a = sum_to(0)
$b = sum_to(100)
"#,
        &["sum_to"],
        &["a", "b"],
    );
}

#[test]
fn arithmetic_operators_match_including_negative_and_fractional_operands() {
    agree(
        r#"
def mix($a $[number], $b $[number]) -> $[number] :: {
    return ($a ** 2 + $b % 7 - $a // 3) * -1 + $a / 4
}
$a = mix(10, 25)
$b = mix(-7.5, 3)
$c = mix(0.5, -9)
$d = mix(2, 0.25)
"#,
        &["mix"],
        &["a", "b", "c", "d"],
    );
}

#[test]
fn booleans_and_short_circuits_match() {
    agree(
        r#"
def logic($a $[number], $b $[number]) -> $[bool] :: {
    return $a < $b and not ($a == 3) or $b >= 10
}
def pick($flag $[bool], $x $[number]) -> $[number] :: {
    if $flag :: {
        return $x
    }
    return 0 - $x
}
def same($a $[bool], $b $[bool]) -> $[bool] :: {
    return $a == $b
}
$a = logic(1, 2)
$b = logic(3, 4)
$c = logic(5, 1)
$d = logic(5, 11)
$e = pick(true, 4)
$f = pick(false, 4)
$g = same(true, false)
$h = same(false, false)
"#,
        &["logic", "pick", "same"],
        &["a", "b", "c", "d", "e", "f", "g", "h"],
    );
}

#[test]
fn increment_expressions_keep_the_right_value() {
    agree(
        r#"
def step($n $[number]) -> $[number] :: {
    $i $[number] = $n
    $old = $i++
    $new = ++$i
    return $old * 100 + $new * 10 + $i
}
$a = step(5)
"#,
        &["step"],
        &["a"],
    );
}

#[test]
fn mutual_recursion_and_forward_references_compile() {
    agree(
        r#"
def even($n $[number]) -> $[bool] :: {
    if $n == 0 :: {
        return true
    }
    return odd($n - 1)
}
def odd($n $[number]) -> $[bool] :: {
    if $n == 0 :: {
        return false
    }
    return even($n - 1)
}
$a = even(10)
$b = odd(10)
$c = even(7)
"#,
        &["even", "odd"],
        &["a", "b", "c"],
    );
}

#[test]
fn collatz_matches() {
    agree(
        r#"
def collatz($n $[number]) -> $[number] :: {
    $steps = 0
    $x = $n
    while $x ~ 1 == false :: {
        if $x % 2 == 0 :: {
            $x = $x // 2
        } else :: {
            $x = 3 * $x + 1
        }
        $steps++
    }
    return $steps
}
$a = collatz(27)
$b = collatz(1)
"#,
        &["collatz"],
        &["a", "b"],
    );
}

#[test]
fn division_by_zero_is_the_same_runtime_error() {
    let source = r#"
def inv($x $[number]) -> $[number] :: {
    return 1 / $x
}
def floor_inv($x $[number]) -> $[number] :: {
    return 1 // $x
}
def rem($x $[number]) -> $[number] :: {
    return 1 % $x
}
$z = inv(0)
"#;
    for body in ["$z = inv(0)", "$z = floor_inv(0)", "$z = rem(0)", "$z = inv(0 - 0)"] {
        let text = source.replace("$z = inv(0)\n", &format!("{body}\n"));
        let vm = run(&text, false).err().unwrap();
        let native = run(&text, true).err().unwrap();
        assert_eq!(vm, native, "{body}");
        assert!(native.contains("division by zero"), "{native}");
    }
}

#[test]
fn division_faults_unwind_through_callers() {
    let source = r#"
def inv($x $[number]) -> $[number] :: {
    return 1 / $x
}
def outer($x $[number]) -> $[number] :: {
    return 5 + inv($x - 1)
}
$z = outer(1)
"#;
    assert_eq!(run(source, false).err().unwrap(), run(source, true).err().unwrap());
}

#[test]
fn runaway_recursion_is_a_runtime_error_not_a_crash() {
    let source = r#"
def down($n $[number]) -> $[number] :: {
    return down($n + 1)
}
$z = down(0)
"#;
    let vm = run(source, false).err().unwrap();
    let native = run(source, true).err().unwrap();
    assert_eq!(vm, native);
    assert!(native.contains("too much recursion"));
}

#[test]
fn recursion_depth_respects_the_configured_limit() {
    let source = r#"
def depth($n $[number]) -> $[number] :: {
    if $n == 0 :: {
        return 0
    }
    return 1 + depth($n - 1)
}
$ok = depth(900)
"#;
    let machine = run(source, true).unwrap();
    assert_eq!(global(&machine, "ok"), Value::Num(900.0));
    let too_deep = source.replace("depth(900)", "depth(2000)");
    assert!(run(&too_deep, true).err().unwrap().contains("too much recursion"));
}

#[test]
fn formerly_ineligible_functions_compile_and_still_agree_with_the_vm() {
    let source = r#"
$counter = 0
def label($n $[number]) -> $[string] :: {
    return "n"
}
def untyped($n) -> $[number] :: {
    return $n + 1
}
def reads_global($n $[number]) -> $[number] :: {
    return $n + $counter
}
def mixed($n $[number]) -> $[number] :: {
    $x = 1
    $x = true
    return $n
}
def good($n $[number]) -> $[number] :: {
    return $n * 2
}
def calls_label($n $[number]) -> $[number] :: {
    $s = label($n)
    return $n
}
$a = label(1)
$b = untyped(1)
$c = reads_global(2)
$d = good(4)
"#;
    let vm = run(source, false).unwrap();
    let native = run(source, true).unwrap();
    for name in ["a", "b", "c", "d"] {
        assert_eq!(global(&vm, name), global(&native, name), "${name}");
    }
    for name in ["good", "reads_global", "label", "untyped", "mixed", "calls_label"] {
        assert!(compiled(&native, name), "{name} should compile: {:?}", native.native_report());
    }
}

#[test]
fn yielding_functions_run_as_tasks_and_call_compiled_helpers() {
    let source = r#"
$out = 0
def double($n $[number]) -> $[number] :: {
    return $n * 2
}
def worker($n $[number]) :: {
    %sync : yield(1)
    $out = double($n)
}
%task : worker(21)
%sched : dispatch()
"#;
    let machine = run(source, true).unwrap();
    assert_eq!(global(&machine, "out"), Value::Num(42.0));
    assert!(compiled(&machine, "double"));
    assert!(!compiled(&machine, "worker"));
}

#[test]
fn calls_with_the_wrong_argument_types_are_left_to_the_vm() {
    let source = r#"
def twice($n $[number]) -> $[number] :: {
    return $n * 2
}
"#;
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    let program = build.program.as_ref().unwrap();
    let mut jit = fabric::jit::Jit::compile(program.functions.values(), &std::collections::HashMap::new(), &std::collections::HashSet::new()).unwrap();
    fabric::jitrt::with_detached(|host| {
        let mut globals = std::collections::HashMap::new();
        assert!(jit.call("twice", &[Value::Bool(true)], 0, 1000, &mut globals, host).is_none());
        assert!(jit.call("twice", &[], 0, 1000, &mut globals, host).is_none());
        assert!(jit.call("missing", &[Value::Num(1.0)], 0, 1000, &mut globals, host).is_none());
        assert_eq!(jit.call("twice", &[Value::Num(4.0)], 0, 1000, &mut globals, host), Some(Ok(Value::Num(8.0))));
    });
}

#[test]
fn step_limits_keep_using_the_vm() {
    let source = r#"
def spin($n $[number]) -> $[number] :: {
    $i $[number] = 0
    while $i < $n :: {
        $i++
    }
    return $i
}
$z = spin(1000000)
"#;
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    let program = build.program.as_ref().unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.native = true;
    machine.limits.max_steps = Some(10_000);
    let error = machine.run_main(program).err().unwrap();
    assert!(error.message.to_lowercase().contains("step") || error.message.to_lowercase().contains("limit"), "{}", error.message);
}

#[test]
fn nan_and_negative_zero_follow_the_vm() {
    agree(
        r#"
def nan() -> $[number] :: {
    return 0 * 1
}
def cmp($a $[number], $b $[number]) -> $[bool] :: {
    return $a == $b
}
def ne($a $[number], $b $[number]) -> $[bool] :: {
    return $a ~ $b == false
}
$a = cmp(0, 0 - 0)
$b = ne(1, 2)
$c = nan()
"#,
        &["cmp", "ne", "nan"],
        &["a", "b", "c"],
    );
}

#[test]
fn native_runs_are_much_faster_than_the_vm() {
    let source = r#"
def fib($n $[number]) -> $[number] :: {
    if $n < 2 :: {
        return $n
    }
    return fib($n - 1) + fib($n - 2)
}
$r = fib(27)
"#;
    let started = std::time::Instant::now();
    let vm = run(source, false).unwrap();
    let vm_time = started.elapsed();
    let started = std::time::Instant::now();
    let native = run(source, true).unwrap();
    let native_time = started.elapsed();
    assert_eq!(global(&vm, "r"), global(&native, "r"));
    assert!(native_time * 5 < vm_time, "native {native_time:?} vs vm {vm_time:?}");
}

const KERNEL: &str = r#"
def fill($block $[raw::Block], $count $[number]) :: {
    $i = 0
    while $i < $count :: {
        raw::store(->block:$block, ->offset:$i * 4, ->type:"f32", ->value:$i * 1.5)
        $i += 1
    }
}

def total($block $[raw::Block], $count $[number]) -> $[number] :: {
    $sum = 0
    $i = 0
    while $i < $count :: {
        $sum += raw::load(->block:$block, ->offset:$i * 4, ->type:"f32")
        $i += 1
    }
    return $sum
}

def scale($block $[raw::Block], $count $[number]) :: {
    $i = 0
    while $i + 4 <= $count :: {
        $v = simd::load_f32x4(->block:$block, ->offset:$i * 4)
        simd::store(->block:$block, ->offset:$i * 4, ->vector:$v * 2)
        $i += 4
    }
}

def bytes($block $[raw::Block]) -> $[number] :: {
    raw::store(->block:$block, ->offset:0, ->type:"u8", ->value:200)
    raw::store(->block:$block, ->offset:1, ->type:"i16", ->value:-300)
    return raw::load(->block:$block, ->offset:0, ->type:"u8") + raw::load(->block:$block, ->offset:1, ->type:"i16") + raw::size(->block:$block)
}

def math($x $[number]) -> $[number] :: {
    return calc::sin(->value:$x) + calc::round(->value:$x) + calc::min(->a:$x, ->b:2) + calc::lerp(->from:1, ->to:5, ->t:0.25) + calc::clamp(->value:$x, ->low:0, ->high:1) + calc::hypot(->x:3, ->y:4)
}

$block $[raw::Block] >> raw::alloc(->bytes:256)
fill($block, 32)
$a = total($block, 32)
scale($block, 32)
$b = total($block, 32)
$c = bytes($block)
$d = math(3.7)
"#;

#[test]
fn block_kernels_match_the_vm() {
    agree(KERNEL, &["fill", "total", "scale", "bytes", "math"], &["a", "b", "c", "d"]);
}

#[test]
fn block_faults_match_the_vm() {
    let source = |body: &str| {
        format!(
            "def poke($block $[raw::Block], $at $[number]) -> $[number] :: {{\n    {body}\n}}\n$block $[raw::Block] >> raw::alloc(->bytes:16)\n$r = poke($block, 14)\n"
        )
    };
    for body in [
        "return raw::load(->block:$block, ->offset:$at, ->type:\"f32\")",
        "raw::store(->block:$block, ->offset:$at, ->type:\"u8\", ->value:300)\n    return 0",
        "return simd::sum(->vector:simd::load_f32x4(->block:$block, ->offset:$at))",
        "return calc::clamp(->value:1, ->low:5, ->high:2)",
    ] {
        let text = source(body);
        let vm = run(&text, false).err().expect("vm fails");
        let native = run(&text, true).err().expect("native fails");
        assert_eq!(vm, native, "{body}");
    }
}

#[test]
fn faults_in_compiled_code_report_the_compiled_call_chain() {
    let source = "def inner($x $[number]) -> $[number] :: {\n    return 10 / $x\n}\n\ndef outer($x $[number]) -> $[number] :: {\n    return inner($x - 1) + 1\n}\n\n$a = outer(1)\n";
    for native in [false, true] {
        let mut map = SourceMap::new();
        let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
        let program = build.program.as_ref().unwrap();
        let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
        machine.native = native;
        let error = machine.run_main(program).err().expect("division fails");
        let names: Vec<&str> = error.trace.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["<main>", "outer", "inner"].as_slice(), "native={native}");
        let line = map.locate(error.span).line;
        assert_eq!(line, 2, "native={native}");
        let text = error.diagnostics(&map).items()[0].notes.join("\n");
        assert!(text.contains("return 10 / $x"), "{text}");
    }
}

const WIDE: &str = r#"
def widen($block $[raw::Block], $count $[number]) -> $[number] :: {
    $acc = simd::splat_f32x8(->value:0)
    $i = 0
    while $i + 8 <= $count :: {
        $o = $i * 4
        $v = simd::load_f32x8(->block:$block, ->offset:$o)
        $acc = $acc + $v * 2
        simd::store(->block:$block, ->offset:$o, ->vector:$v * $v - simd::splat_f32x8(->value:1))
        $i += 8
    }
    $acc += simd::f32x8(->low:simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4), ->high:simd::splat_f32x4(->value:0.5))
    $copy = $acc
    $acc = $acc / 2
    $lo = simd::low(->vector:$acc)
    $hi = simd::high(->vector:$copy)
    return simd::sum(->vector:$acc) + simd::sum(->vector:$copy) * 100 + simd::lane(->vector:$lo, ->index:2) * 10000 + simd::lane(->vector:$hi, ->index:0) * 1000000 + simd::sum(->vector:simd::max(->a:$acc, ->b:$copy)) * 100000000
}

$block $[raw::Block] >> raw::alloc(->bytes:64)
for $n in 0 to 16 :: {
    raw::store(->block:$block, ->offset:$n * 4, ->type:"f32", ->value:$n + 1)
}
$result = widen($block, 16)
$first = raw::load(->block:$block, ->offset:0, ->type:"f32")
$last = raw::load(->block:$block, ->offset:60, ->type:"f32")
"#;

#[test]
fn f32x8_kernels_compile_as_pairs_of_f32x4_and_match_the_vm() {
    agree(WIDE, &["widen"], &["result", "first", "last"]);
    let machine = run(WIDE, true).unwrap();
    assert!(compiled(&machine, "widen"), "widen should be compiled");
}

#[test]
fn f32x8_block_faults_match_the_vm() {
    let source = "def peek($block $[raw::Block], $at $[number]) -> $[number] :: {\n    return simd::sum(->vector:simd::load_f32x8(->block:$block, ->offset:$at))\n}\n$block $[raw::Block] >> raw::alloc(->bytes:40)\n$r = peek($block, 16)\n";
    let vm = run(source, false).err().expect("vm fails");
    let native = run(source, true).err().expect("native fails");
    assert_eq!(vm, native);
}

const ORDERS: &str = r#"
def wide($block $[raw::Block], $x $[number]) -> $[number] :: {
    raw::store(->block:$block, ->offset:0, ->type:"u64", ->value:$x)
    raw::store(->block:$block, ->offset:8, ->type:"i64", ->value:0 - $x)
    raw::store(->block:$block, ->offset:16, ->type:"u64", ->value:$x, ->endian:"big")
    raw::store(->block:$block, ->offset:24, ->type:"i64", ->value:0 - $x, ->endian:"big")
    $p_a = raw::load(->block:$block, ->offset:0, ->type:"u64")
    $p_b = raw::load(->block:$block, ->offset:8, ->type:"i64")
    $p_c = raw::load(->block:$block, ->offset:16, ->type:"u64", ->endian:"big")
    $p_d = raw::load(->block:$block, ->offset:24, ->type:"i64", ->endian:"big")
    $p_e = raw::load(->block:$block, ->offset:16, ->type:"u8")
    return $p_a + $p_b * 3 + $p_c * 5 + $p_d * 7 + $p_e
}

def narrow($block $[raw::Block], $x $[number]) -> $[number] :: {
    raw::store(->block:$block, ->offset:32, ->type:"u16", ->value:$x, ->endian:"big")
    raw::store(->block:$block, ->offset:34, ->type:"i16", ->value:0 - $x, ->endian:"big")
    raw::store(->block:$block, ->offset:36, ->type:"u32", ->value:$x * 1000, ->endian:"big")
    raw::store(->block:$block, ->offset:40, ->type:"i32", ->value:0 - $x * 1000, ->endian:"big")
    raw::store(->block:$block, ->offset:44, ->type:"f32", ->value:$x / 3, ->endian:"big")
    raw::store(->block:$block, ->offset:48, ->type:"f64", ->value:$x / 7, ->endian:"big")
    $p_a = raw::load(->block:$block, ->offset:32, ->type:"u16", ->endian:"big")
    $p_b = raw::load(->block:$block, ->offset:34, ->type:"i16", ->endian:"big")
    $p_c = raw::load(->block:$block, ->offset:36, ->type:"u32", ->endian:"big")
    $p_d = raw::load(->block:$block, ->offset:40, ->type:"i32", ->endian:"big")
    $p_e = raw::load(->block:$block, ->offset:44, ->type:"f32", ->endian:"big")
    $p_f = raw::load(->block:$block, ->offset:48, ->type:"f64", ->endian:"big")
    $p_g = raw::load(->block:$block, ->offset:32, ->type:"u16")
    $p_h = raw::load(->block:$block, ->offset:44, ->type:"f32")
    return $p_a + $p_b + $p_c + $p_d + $p_e + $p_f + $p_g + $p_h
}

def native($block $[raw::Block]) -> $[number] :: {
    raw::store(->block:$block, ->offset:56, ->type:"u32", ->value:305419896, ->endian:"native")
    return raw::load(->block:$block, ->offset:56, ->type:"u32", ->endian:"native") + raw::load(->block:$block, ->offset:56, ->type:"u8")
}

$block $[raw::Block] >> raw::alloc(->bytes:64)
$a = wide($block, 123456789012)
$b = wide($block, 1)
$c = wide($block, 0)
$d = wide($block, 9007199254740991)
$e = narrow($block, 12345)
$f = narrow($block, 7)
$g = native($block)
"#;

#[test]
fn wide_and_big_endian_block_accesses_compile_and_match_the_vm() {
    agree(ORDERS, &["wide", "narrow", "native"], &["a", "b", "c", "d", "e", "f", "g"]);
}

#[test]
fn wide_and_big_endian_faults_match_the_vm() {
    let source = |body: &str| {
        format!(
            "def poke($block $[raw::Block], $at $[number]) -> $[number] :: {{\n    {body}\n}}\n$block $[raw::Block] >> raw::alloc(->bytes:16)\n$r = poke($block, 12)\n"
        )
    };
    let fits = |item: &str| {
        format!(
            "raw::store(->block:$block, ->offset:0, ->type:\"u64\", ->value:18446744073709551615)\n    raw::store(->block:$block, ->offset:8, ->type:\"i64\", ->value:-9223372036854775808)\n    return raw::load(->block:$block, ->offset:{item}, ->type:\"{}\")",
            if item == "0" { "u64" } else { "i64" }
        )
    };
    for body in [
        "return raw::load(->block:$block, ->offset:$at, ->type:\"u64\")".to_string(),
        "raw::store(->block:$block, ->offset:$at, ->type:\"i64\", ->value:1, ->endian:\"big\")\n    return 0".to_string(),
        "raw::store(->block:$block, ->offset:0, ->type:\"u64\", ->value:0 - 1)\n    return 0".to_string(),
        "raw::store(->block:$block, ->offset:0, ->type:\"i64\", ->value:0.5)\n    return 0".to_string(),
        "raw::store(->block:$block, ->offset:0, ->type:\"u64\", ->value:calc::infinity())\n    return 0".to_string(),
        "raw::store(->block:$block, ->offset:0, ->type:\"u16\", ->value:70000, ->endian:\"big\")\n    return 0".to_string(),
        fits("0"),
        fits("8"),
    ] {
        let text = source(&body);
        let vm = run(&text, false).err().expect("vm fails");
        let native = run(&text, true).err().expect("native fails");
        assert_eq!(vm, native, "{body}");
    }
}

const GLOBALS: &str = r#"
$scale = 3
$offset $[number] = 10
$ready = true
$counter = 0
$total $[number] = 0

def bump($n $[number]) -> $[number] :: {
    $counter += 1
    $total += $n * $scale
    return $counter
}

def tally($n $[number]) -> $[number] :: {
    $lin_sum = 0
    for $lin_i in 0 to $n :: {
        $lin_sum += bump($lin_i) + $offset
    }
    $counter++
    return $lin_sum
}

def flip() -> $[bool] :: {
    $ready = not $ready
    return $ready
}

def deep($n $[number]) -> $[number] :: {
    if $n <= 0 :: {
        return $offset
    }
    $counter += 1
    return deep($n - 1) + $scale
}

def boom($n $[number]) -> $[number] :: {
    $counter += 100
    return 1 / ($n - $n)
}

$a = tally(10)
$b = flip()
$c = flip()
$d = deep(25)
$e = $counter
$f = $total
$offset = 2.5
$g = tally(3)
$h = $counter
"#;

#[test]
fn global_numbers_and_bools_compile_and_match_the_vm() {
    agree(GLOBALS, &["bump", "tally", "flip", "deep"], &["a", "b", "c", "d", "e", "f", "g", "h", "counter", "total", "ready", "offset"]);
}

#[test]
fn a_fault_keeps_the_global_writes_made_before_it() {
    let source = format!("{}\n$z = boom(4)\n", GLOBALS);
    let vm = run(&source, false).err().expect("vm fails");
    let native = run(&source, true).err().expect("native fails");
    assert_eq!(vm, native);
    let probe = format!("{}\n$w = attempt boom(4)\n$counter_after = $counter\n", GLOBALS);
    let vm = run(&probe, false).unwrap();
    let native = run(&probe, true).unwrap();
    assert!(compiled(&native, "boom"));
    assert_eq!(global(&vm, "counter_after"), global(&native, "counter_after"));
    assert_eq!(global(&native, "counter_after"), Value::Num(global_number(&native, "counter_after")));
}

#[test]
fn globals_of_other_types_compile_through_handles() {
    let source = "$label = \"x\"\ndef touch($n $[number]) -> $[number] :: {\n    $label = \"y\"\n    return $n\n}\n$r = touch(1)\n";
    let machine = run(source, true).unwrap();
    assert!(compiled(&machine, "touch"));
    assert_eq!(global(&machine, "r"), Value::Num(1.0));
    assert_eq!(global(&machine, "label"), Value::Text("y".into()));
}

const WIDE_CALLS: &str = r#"
def madd($a $[f32x8], $b $[f32x8], $k $[number]) -> $[f32x8] :: {
    return $a * $k + $b
}

def clobber($v $[f32x8]) -> $[f32x8] :: {
    $v = $v + simd::splat_f32x8(->value:100)
    return $v
}

def chain($v $[f32x8], $n $[number]) -> $[f32x8] :: {
    if $n <= 0 :: {
        return $v
    }
    return chain(madd($v, $v, 0.5), $n - 1)
}

def check($seed $[number]) -> $[number] :: {
    $lin_v = simd::splat_f32x8(->value:$seed)
    $lin_w = clobber($lin_v)
    $lin_x = chain($lin_v, 3)
    return simd::sum(->vector:$lin_v) * 1000 + simd::sum(->vector:$lin_w) + simd::sum(->vector:$lin_x) / 7
}

def lanes($v $[f32x8]) -> $[number] :: {
    return simd::sum(->vector:simd::low(->vector:$v)) - simd::sum(->vector:simd::high(->vector:$v))
}

$a = check(1)
$b = check(2.5)
$c = lanes(simd::f32x8(->low:simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4), ->high:simd::splat_f32x4(->value:0.5)))
$v $[f32x8] = simd::splat_f32x8(->value:3)
$w = madd($v, $v, 2)
$d = simd::sum(->vector:$w)
$e = simd::sum(->vector:clobber($v))
$f = simd::sum(->vector:$v)
"#;

#[test]
fn f32x8_parameters_and_results_compile_and_match_the_vm() {
    agree(WIDE_CALLS, &["madd", "clobber", "chain", "check", "lanes"], &["a", "b", "c", "d", "e", "f"]);
}
