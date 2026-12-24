#![cfg(feature = "ffi")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

const LIBRARY: &str = r#"
use std::ffi::{c_char, CStr};

static GREETING: &[u8] = b"hello from native\0";

#[unsafe(no_mangle)]
pub extern "C" fn add_i32(a: i32, b: i32) -> i32 { a.wrapping_add(b) }

#[unsafe(no_mangle)]
pub extern "C" fn scale(x: f64, k: f64) -> f64 { x * k }

#[unsafe(no_mangle)]
pub extern "C" fn mix(a: i32, x: f64, b: u8, y: f32) -> f64 { a as f64 + x + b as f64 + y as f64 }

#[unsafe(no_mangle)]
pub extern "C" fn is_even(n: i64) -> bool { n % 2 == 0 }

#[unsafe(no_mangle)]
pub extern "C" fn negate_i8(a: i8) -> i8 { a.wrapping_neg() }

#[unsafe(no_mangle)]
pub extern "C" fn add_u8(a: u8, b: u8) -> u8 { a.wrapping_add(b) }

#[unsafe(no_mangle)]
pub extern "C" fn big() -> i64 { 1 << 60 }

#[unsafe(no_mangle)]
pub extern "C" fn greeting() -> *const c_char { GREETING.as_ptr() as *const c_char }

#[unsafe(no_mangle)]
pub extern "C" fn nothing() -> *const c_char { std::ptr::null() }

#[unsafe(no_mangle)]
pub extern "C" fn str_len(s: *const c_char) -> i32 { unsafe { CStr::from_ptr(s).to_bytes().len() as i32 } }

#[unsafe(no_mangle)]
pub extern "C" fn noop() {}

#[unsafe(no_mangle)]
pub extern "C" fn fill_bytes(p: *mut u8, n: i32, v: u8) { unsafe { std::ptr::write_bytes(p, v, n as usize) } }

#[unsafe(no_mangle)]
pub extern "C" fn sum_u32(p: *const u32, n: i32) -> i64 { let mut t = 0i64; for i in 0..n as usize { t += unsafe { *p.add(i) } as i64; } t }

#[unsafe(no_mangle)]
pub extern "C" fn null_ptr() -> *const u8 { std::ptr::null() }

#[unsafe(no_mangle)]
pub extern "C" fn echo_ptr(p: *const u8) -> *const u8 { p }
"#;

fn library() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ffi-fixture");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("fixture.rs");
        std::fs::write(&source, LIBRARY).unwrap();
        let output = dir.join(format!("{}fabfixture{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX));
        let status = Command::new("rustc")
            .args(["--edition", "2024", "--crate-type", "cdylib", "-O", "-o"])
            .arg(&output)
            .arg(&source)
            .status()
            .expect("rustc is required to build the FFI fixture");
        assert!(status.success());
        output
    })
}

fn quoted(path: &PathBuf) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

fn program(body: &str) -> String {
    format!(
        "$lib $[bridge::Lib] >> bridge::open(->path:\"{}\")\n{body}",
        quoted(library())
    )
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

fn try_run(source: &str) -> Result<Machine, String> {
    let build = build(source);
    let program = build.program.as_ref().unwrap_or_else(|| panic!("{:#?}", build.diags.items()));
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(program).map_err(|error| error.message)?;
    Ok(machine)
}

fn run(body: &str) -> Machine {
    try_run(&program(body)).unwrap()
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

#[test]
fn integers_and_floats_round_trip() {
    let machine = run("$a = bridge::call($lib, \"add_i32(i32, i32) -> i32\", 40, 2)\n$b = bridge::call($lib, \"scale(f64, f64) -> f64\", 1.5, 4)\n");
    assert_eq!(global(&machine, "a"), Value::Num(42.0));
    assert_eq!(global(&machine, "b"), Value::Num(6.0));
}

#[test]
fn mixed_integer_and_float_arguments_keep_their_positions() {
    let machine = run("$m = bridge::call($lib, \"mix(i32, f64, u8, f32) -> f64\", 1, 2.5, 3, 0.5)\n");
    assert_eq!(global(&machine, "m"), Value::Num(7.0));
}

#[test]
fn narrow_integer_results_are_sign_correct() {
    let machine = run("$n = bridge::call($lib, \"negate_i8(i8) -> i8\", 5)\n$w = bridge::call($lib, \"add_u8(u8, u8) -> u8\", 200, 100)\n");
    assert_eq!(global(&machine, "n"), Value::Num(-5.0));
    assert_eq!(global(&machine, "w"), Value::Num(44.0));
}

#[test]
fn bools_and_strings_marshal() {
    let machine = run("$e = bridge::call($lib, \"is_even(i64) -> bool\", 10)\n$o = bridge::call($lib, \"is_even(i64) -> bool\", 7)\n$g = bridge::call($lib, \"greeting() -> str\")\n$l = bridge::call($lib, \"str_len(str) -> i32\", \"fabric\")\n");
    assert_eq!(global(&machine, "e"), Value::Bool(true));
    assert_eq!(global(&machine, "o"), Value::Bool(false));
    assert_eq!(global(&machine, "g"), Value::Text("hello from native".into()));
    assert_eq!(global(&machine, "l"), Value::Num(6.0));
}

#[test]
fn void_functions_return_nil() {
    let machine = run("$v = bridge::call($lib, \"noop()\")\n");
    assert_eq!(global(&machine, "v"), Value::Nil);
}

#[test]
fn a_literal_signature_gives_the_call_a_static_type() {
    let source = program("$s $[string] = bridge::call($lib, \"add_i32(i32, i32) -> i32\", 1, 2)\n");
    assert_eq!(errors(&build(&source)), vec!["E0302"]);
}

#[test]
fn capabilities_pass_to_functions_as_typed_parameters() {
    let machine = run("def twice($l $[bridge::Lib], $n $[number]) -> $[number] :: {\n    return bridge::call($l, \"add_i32(i32, i32) -> i32\", $n, $n)\n}\n$r = twice($lib, 21)\n");
    assert_eq!(global(&machine, "r"), Value::Num(42.0));
}

#[test]
fn closing_a_library_consumes_it() {
    let b = build(&program("bridge::close(move $lib)\n$x = bridge::call($lib, \"noop()\")\n"));
    assert!(errors(&b).contains(&"E0630"), "{:#?}", b.diags.items());
}

#[test]
fn signature_errors_are_reported_at_compile_time() {
    let cases = [
        ("$x = bridge::call($lib, \"add_i32(int) -> i32\", 1)\n", "E0620"),
        ("$x = bridge::call($lib, \"add_i32(i32, i32) -> i32\", 1)\n", "E0621"),
        ("$x = bridge::call($lib, \"add_i32(i32, i32) -> i32\", 1, \"2\")\n", "E0305"),
        ("$x = bridge::call($lib)\n", "E0401"),
        ("$x = bridge::call($lib, \"noop()\", ->extra:1)\n", "E0415"),
    ];
    for (body, code) in cases {
        assert_eq!(errors(&build(&program(body))), vec![code], "{body}");
    }
}

#[test]
fn open_is_restricted_to_the_program_boundary() {
    let source = "def load() -> $[bridge::Lib] :: {\n    $l $[bridge::Lib] >> bridge::open(->path:\"x\")\n    return $l\n}\n";
    assert!(errors(&build(source)).contains(&"E0622"));
}

#[test]
fn libraries_cannot_be_ambient_or_assigned_plainly() {
    let source = "$lib = bridge::open(->path:\"x\")\n";
    assert!(!errors(&build(source)).is_empty());
}

#[test]
fn runtime_marshalling_errors_name_the_argument() {
    let cases = [
        ("$x = bridge::call($lib, \"add_u8(u8, u8) -> u8\", 300, 1)\n", "out of range"),
        ("$x = bridge::call($lib, \"add_i32(i32, i32) -> i32\", 1.5, 1)\n", "whole number"),
        ("$x = bridge::call($lib, \"nothing() -> str\")\n", "null string"),
        ("$x = bridge::call($lib, \"big() -> i64\")\n", "exactly"),
        ("$x = bridge::call($lib, \"missing_symbol()\")\n", "not found"),
        ("$x = bridge::call($lib, \"str_len(str) -> i32\", \"a\\u{0}b\")\n", "NUL"),
    ];
    for (body, expected) in cases {
        let error = try_run(&program(body)).err().unwrap_or_else(|| panic!("{body} should fail"));
        assert!(error.contains(expected), "{body}: {error}");
    }
}

#[test]
fn missing_libraries_fail_cleanly() {
    let error = try_run("$lib $[bridge::Lib] >> bridge::open(->path:\"definitely-not-a-library\")\n").err().unwrap();
    assert!(error.contains("cannot load"), "{error}");
}

#[test]
fn bytecode_round_trips_with_ffi_calls() {
    let source = program("$a = bridge::call($lib, \"add_i32(i32, i32) -> i32\", 1, 2)\n");
    let build = build(&source);
    let program = build.program.as_ref().unwrap();
    let bytes = fabric::codec::encode(program, None);
    let image = fabric::codec::decode(&bytes).unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(&image.program).unwrap();
    assert_eq!(global(&machine, "a"), Value::Num(3.0));
}

#[test]
fn a_raw_block_is_passed_as_a_pointer_and_c_can_write_into_it() {
    let machine = run(
        "$b $[raw::Block] >> raw::alloc(->bytes:16)\n\
         bridge::call($lib, \"fill_bytes(ptr, i32, u8)\", $b, 16, 7)\n\
         $v = raw::load(->block:$b, ->offset:12, ->type:\"u32\")\n\
         raw::free(move $b)\n",
    );
    assert_eq!(global(&machine, "v"), Value::Num(117901063.0));
}

#[test]
fn c_reads_what_fabric_stored_through_a_pointer() {
    let machine = run(
        "$b $[raw::Block] >> raw::alloc(->bytes:16)\n\
         raw::store(->block:$b, ->offset:0, ->type:\"u32\", ->value:10)\n\
         raw::store(->block:$b, ->offset:4, ->type:\"u32\", ->value:20)\n\
         raw::store(->block:$b, ->offset:8, ->type:\"u32\", ->value:30)\n\
         $t = bridge::call($lib, \"sum_u32(ptr, i32) -> i64\", $b, 3)\n\
         raw::free(move $b)\n",
    );
    assert_eq!(global(&machine, "t"), Value::Num(60.0));
}

#[test]
fn pointers_come_back_as_addresses_and_null_is_zero() {
    let machine = run(
        "$b $[raw::Block] >> raw::alloc(->bytes:8)\n\
         $addr = raw::address(->block:$b)\n\
         $echo = bridge::call($lib, \"echo_ptr(ptr) -> ptr\", $b)\n\
         $echo2 = bridge::call($lib, \"echo_ptr(ptr) -> ptr\", $addr)\n\
         $null = bridge::call($lib, \"null_ptr() -> ptr\")\n\
         raw::free(move $b)\n",
    );
    assert_eq!(global(&machine, "echo"), global(&machine, "addr"));
    assert_eq!(global(&machine, "echo2"), global(&machine, "addr"));
    assert_eq!(global(&machine, "null"), Value::Num(0.0));
}

#[test]
fn pointer_arguments_are_type_checked() {
    let source = program("$x = bridge::call($lib, \"echo_ptr(ptr) -> ptr\", \"text\")\n");
    assert!(errors(&build(&source)).contains(&"E0305"));
    let message = try_run(&program("$x = bridge::call($lib, \"echo_ptr(ptr) -> ptr\", -1)\n")).err().unwrap();
    assert!(message.contains("non-negative"), "{message}");
}

#[test]
fn a_freed_block_cannot_be_handed_to_c() {
    let source = program("$b $[raw::Block] >> raw::alloc(->bytes:8)\nraw::free(move $b)\n$x = bridge::call($lib, \"echo_ptr(ptr) -> ptr\", $b)\n");
    assert!(errors(&build(&source)).contains(&"E0630"));
}
