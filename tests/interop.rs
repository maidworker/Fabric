#![cfg(all(feature = "ffi", target_os = "linux"))]

use fabric::diag::Severity;
use fabric::driver::{compile, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn try_run(source: &str) -> Result<Machine, String> {
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    let errors: Vec<_> = build.diags.items().iter().filter(|item| item.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let program = build.program.as_ref().unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(program).map_err(|error| error.message)?;
    Ok(machine)
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

const LIBC: &str = "$libc $[bridge::Lib] >> bridge::open(->path:\"libc.so.6\")\n";

#[test]
fn variadic_calls_state_their_extra_types() {
    let machine = try_run(&format!(
        "{LIBC}$buf $[raw::Block] >> raw::alloc(->bytes:64)\n\
         $address = raw::address(->block:$buf)\n\
         $n = bridge::call($libc, \"snprintf(ptr, u64, str, ..., i32, f64, str) -> i32\", $address, 64, \"%d|%.2f|%s\", 42, 2.5, \"ok\")\n\
         $text = raw::load_text(->block:$buf, ->offset:0, ->length:$n)\n"
    ))
    .unwrap();
    assert_eq!(global(&machine, "text"), Value::Text("42|2.50|ok".into()));
    assert_eq!(global(&machine, "n"), Value::Num(10.0));
}

#[test]
fn c_calls_back_into_fabric_function_values() {
    let machine = try_run(&format!(
        "{LIBC}\
def compare($a $[number], $b $[number]) -> $[number] :: {{\n\
    $x = bridge::peek(->address:$a, ->type:\"i32\")\n\
    $y = bridge::peek(->address:$b, ->type:\"i32\")\n\
    if $x < $y :: {{\n\
        return -1\n\
    }}\n\
    if $x > $y :: {{\n\
        return 1\n\
    }}\n\
    return 0\n\
}}\n\
$buf $[raw::Block] >> raw::alloc(->bytes:20)\n\
raw::store(->block:$buf, ->offset:0, ->type:\"i32\", ->value:5)\n\
raw::store(->block:$buf, ->offset:4, ->type:\"i32\", ->value:3)\n\
raw::store(->block:$buf, ->offset:8, ->type:\"i32\", ->value:9)\n\
raw::store(->block:$buf, ->offset:12, ->type:\"i32\", ->value:1)\n\
raw::store(->block:$buf, ->offset:16, ->type:\"i32\", ->value:7)\n\
$cb = bridge::callback(->signature:\"cmp(ptr, ptr) -> i32\", ->function:def compare)\n\
bridge::call($libc, \"qsort(ptr, u64, u64, ptr)\", raw::address(->block:$buf), 5, 4, $cb)\n\
bridge::callback_free(->address:$cb)\n\
$first = raw::load(->block:$buf, ->offset:0, ->type:\"i32\")\n\
$last = raw::load(->block:$buf, ->offset:16, ->type:\"i32\")\n"
    ));
    let machine = machine.unwrap();
    assert_eq!(global(&machine, "first"), Value::Num(1.0));
    assert_eq!(global(&machine, "last"), Value::Num(9.0));
}

#[test]
fn failures_inside_callbacks_surface_after_the_c_call_returns() {
    let error = try_run(&format!(
        "{LIBC}\
def broken($a $[number], $b $[number]) -> $[number] :: {{\n\
    return 1 / ($a - $a)\n\
}}\n\
$buf $[raw::Block] >> raw::alloc(->bytes:8)\n\
$cb = bridge::callback(->signature:\"cmp(ptr, ptr) -> i32\", ->function:def broken)\n\
bridge::call($libc, \"qsort(ptr, u64, u64, ptr)\", raw::address(->block:$buf), 2, 4, $cb)\n"
    ))
    .err()
    .expect("the callback failure is reported");
    assert!(error.contains("division by zero"), "{error}");
}

#[test]
fn global_variables_are_read_and_written_through_their_symbol() {
    let machine = try_run(&format!(
        "{LIBC}$at = bridge::symbol($libc, ->name:\"optind\")\n\
         $before = bridge::peek(->address:$at, ->type:\"i32\")\n\
         bridge::poke(->address:$at, ->type:\"i32\", ->value:7)\n\
         $after = bridge::peek(->address:$at, ->type:\"i32\")\n"
    ))
    .unwrap();
    assert_eq!(global(&machine, "before"), Value::Num(1.0));
    assert_eq!(global(&machine, "after"), Value::Num(7.0));
}

#[test]
fn dynamic_variadic_signatures_work_like_the_generated_wrappers() {
    let machine = try_run(&format!(
        "{LIBC}def say_v2($lib $[bridge::Lib], $block $[number], $format $[string], $type1 $[string], $value1, $type2 $[string], $value2) -> $[number] :: {{\n\
    return bridge::call($lib, str::format(\"snprintf(ptr, u64, str, ..., {{}}, {{}}) -> i32\", $type1, $type2), $block, 32, $format, $value1, $value2)\n\
}}\n\
$buf $[raw::Block] >> raw::alloc(->bytes:32)\n\
$n = say_v2($libc, raw::address(->block:$buf), \"%d-%s\", \"i32\", 5, \"str\", \"x\")\n\
$text = raw::load_text(->block:$buf, ->offset:0, ->length:$n)\n"
    ))
    .unwrap();
    assert_eq!(global(&machine, "text"), Value::Text("5-x".into()));
}
