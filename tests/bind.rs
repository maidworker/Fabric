#![cfg(feature = "ffi")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use fabric::cheader::{self, Options};

const LIBRARY: &str = r#"
use std::ffi::{c_char, c_void, CStr};

#[repr(C)] #[derive(Clone, Copy)] pub struct Vec2 { x: f32, y: f32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Color { r: u8, g: u8, b: u8, a: u8 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Big { a: f64, b: f64, c: f64 }
#[repr(C)] pub struct Rect { pos: Vec2, size: Vec2, tags: [i32; 4] }

static NAME: &[u8] = b"sample lib\0";

#[unsafe(no_mangle)] pub extern "C" fn sample_add(a: i32, b: i32) -> i32 { a + b }
#[unsafe(no_mangle)] pub extern "C" fn sample_name() -> *const c_char { NAME.as_ptr() as *const c_char }
#[unsafe(no_mangle)] pub extern "C" fn sample_scale(v: Vec2, k: f32) -> Vec2 { Vec2 { x: v.x * k, y: v.y * k } }
#[unsafe(no_mangle)] pub extern "C" fn sample_dot(a: Vec2, b: Vec2) -> f32 { a.x * b.x + a.y * b.y }
#[unsafe(no_mangle)] pub extern "C" fn sample_tint(c: Color, d: u8) -> Color { Color { r: c.r.wrapping_add(d), g: c.g.wrapping_add(d), b: c.b.wrapping_add(d), a: c.a } }
#[unsafe(no_mangle)] pub extern "C" fn sample_big(x: f64) -> Big { Big { a: x, b: x * 2.0, c: x * 3.0 } }
#[unsafe(no_mangle)] pub extern "C" fn sample_big_sum(b: Big) -> f64 { b.a + b.b + b.c }
#[unsafe(no_mangle)] pub extern "C" fn sample_open(path: *const c_char, mode: i32) -> *mut c_void {
    let length = unsafe { CStr::from_ptr(path) }.to_bytes().len();
    (0x1000 + length * 16 + mode as usize) as *mut c_void
}
#[unsafe(no_mangle)] pub extern "C" fn sample_close(_h: *mut c_void) {}
#[unsafe(no_mangle)] pub extern "C" fn sample_fill(p: *mut u8, n: usize, v: u8) -> i32 { unsafe { std::ptr::write_bytes(p, v, n) }; n as i32 }
#[unsafe(no_mangle)] pub extern "C" fn sample_set_callback(_h: *mut c_void, _cb: *const c_void, _u: *mut c_void) {}
#[unsafe(no_mangle)] pub extern "C" fn sample_is_ok(flag: bool) -> bool { !flag }
#[unsafe(no_mangle)] pub extern "C" fn sample_rect_area(r: *const Rect, out: *mut f32) { unsafe { *out = (*r).size.x * (*r).size.y } }
#[unsafe(no_mangle)] pub static mut sample_global: i32 = 9;
#[unsafe(no_mangle)] pub extern "C" fn sample_big_int() -> i64 { 1 << 40 }
"#;

fn library() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bind-fixture");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("sample.rs");
        std::fs::write(&source, LIBRARY).unwrap();
        let output = dir.join(format!("{}samplelib{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX));
        let status = Command::new("rustc")
            .args(["--edition", "2024", "--crate-type", "cdylib", "-O", "-o"])
            .arg(&output)
            .arg(&source)
            .status()
            .expect("rustc is required to build the bind fixture");
        assert!(status.success());
        output
    })
}

fn header() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/headers/sample.h")
}

fn project(name: &str, main: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bind-projects").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::copy(header(), dir.join("sample.h")).unwrap();
    std::fs::write(
        dir.join("Fabric.toml"),
        "[package]\nname = \"bindtest\"\nversion = \"0.1.0\"\n\n[bindings]\nsample = { header = \"sample.h\", library = \"samplelib\" }\n",
    )
    .unwrap();
    let path = library().to_string_lossy().replace('\\', "\\\\");
    let preamble = format!(
        "* put io from fabric\n$out $[io::Stdout] >> io::stdout()\n$lib $[bridge::Lib] >> bridge::open(->path:\"{path}\")\ndef say($sink $[io::Sink], $text $[string]) :: {{\n    emit $sink {{\n        io::push($text)\n    }}\n}}\n"
    );
    std::fs::write(dir.join("src/main.f"), format!("{preamble}{main}")).unwrap();
    dir
}

fn run(dir: &Path) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_fabric")).arg("run").arg("--headless").arg(dir).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    (output.status.success(), text)
}

fn output_of(name: &str, main: &str) -> String {
    library();
    let dir = project(name, main);
    let (ok, text) = run(&dir);
    assert!(ok, "{text}");
    text
}

fn model() -> cheader::Model {
    cheader::import(&header(), &Options::default()).unwrap()
}

fn generated() -> String {
    cheader::generate(&model(), "sample", Some("samplelib"), "sample.h").0
}

#[test]
fn constants_enums_and_macros_are_exported() {
    let text = generated();
    for expected in [
        "def sample::MODE_AUTO() -> $[number] :: {\n    return 10\n}",
        "def sample::MODE_LAST() -> $[number] :: {\n    return 11\n}",
        "def sample::SAMPLE_VERSION() -> $[number] :: {\n    return 196610\n}",
        "def sample::SAMPLE_NAME() -> $[string] :: {\n    return \"sample lib\"\n}",
        "def sample::FLAG_B() -> $[number] :: {\n    return 2\n}",
        "def sample::library() -> $[string]",
    ] {
        assert!(text.contains(expected), "missing {expected}\n{text}");
    }
    assert!(!text.contains("sample::BIT"), "function-like macros are not constants");
}

#[test]
fn struct_layouts_follow_c_rules() {
    let model = model();
    let names = model.names();
    let layout = |name: &str| model.record_layout(names[name]).unwrap();
    assert_eq!((layout("Vec2").size, layout("Vec2").align), (8, 4));
    assert_eq!(layout("Color").size, 4);
    let rect = layout("Rect");
    assert_eq!(rect.size, 32);
    let offset = |field: &str| rect.fields.iter().find(|f| f.name == field).unwrap().offset;
    assert_eq!((offset("pos"), offset("tags")), (0, 16));
    let flags = layout("Flags");
    assert_eq!(flags.size, 8);
    assert_eq!(flags.fields.iter().find(|f| f.name == "rest").unwrap().offset, 4);
    let lo = flags.fields.iter().find(|f| f.name == "lo").unwrap();
    assert_eq!(lo.bits, Some((0, 3)));
    assert_eq!(flags.fields.iter().find(|f| f.name == "hi").unwrap().bits, Some((3, 5)));
}

#[test]
fn unsupported_functions_are_reported_not_silently_dropped() {
    let (text, notes) = cheader::generate(&model(), "sample", None, "sample.h");
    assert!(!text.contains("sample::sample_number"));
    assert!(!text.contains("sample::helper"));
    assert!(notes.iter().any(|n| n.contains("sample_number") && n.contains("union")), "{notes:?}");
}

#[test]
fn variadics_globals_and_bit_fields_get_wrappers() {
    let (text, _) = cheader::generate(&model(), "sample", None, "sample.h");
    for name in ["sample_printf_v0", "sample_printf_v1", "sample_printf_v4", "get_sample_global", "set_sample_global", "address_sample_global", "Flags_get_lo", "Flags_set_hi"] {
        assert!(text.contains(&format!("sample::{name}")), "{name}");
    }
    assert!(!text.contains("sample::sample_printf_v5"));
}

#[test]
fn global_and_bit_field_accessors_work_at_run_time() {
    let text = output_of(
        "accessors",
        "say($out, str::format(\"{}\\n\", sample::get_sample_global($lib)))\n\
         sample::set_sample_global($lib, 31)\n\
         say($out, str::format(\"{}\\n\", sample::get_sample_global($lib)))\n\
         $flags $[raw::Block] >> raw::alloc(->bytes:sample::Flags_sizeof())\n\
         sample::Flags_set_lo($flags, 0, 5)\n\
         sample::Flags_set_hi($flags, 0, 19)\n\
         sample::Flags_set_rest($flags, 0, 77)\n\
         sample::Flags_set_lo($flags, 0, 6)\n\
         say($out, str::format(\"{} {} {}\\n\", sample::Flags_get_lo($flags, 0), sample::Flags_get_hi($flags, 0), sample::Flags_get_rest($flags, 0)))\n\
         say($out, str::format(\"{}\\n\", raw::load(->block:$flags, ->offset:0, ->type:\"u8\")))\n",
    );
    assert_eq!(text, format!("9\n31\n6 19 77\n{}\n", 6 | (19 << 3)));
}

#[test]
fn scalar_functions_strings_and_pointers_work_through_the_bindings() {
    let text = output_of(
        "scalars",
        "$v = sample::sample_add($lib, ->a:40, ->b:2)\n\
         say($out, str::format(\"{} {}\\n\", $v, sample::sample_name($lib)))\n\
         $h = sample::sample_open($lib, \"abc\", sample::MODE_AUTO())\n\
         say($out, str::format(\"{} {}\\n\", $h, sample::sample_big_int($lib)))\n\
         sample::sample_close($lib, $h)\n\
         $buf $[raw::Block] >> raw::alloc(->bytes:8)\n\
         $n = sample::sample_fill($lib, $buf, 8, 7)\n\
         say($out, str::format(\"{} {}\\n\", $n, raw::load(->block:$buf, ->offset:7, ->type:\"u8\")))\n\
         say($out, str::format(\"{} {}\\n\", sample::sample_is_ok($lib, true), sample::sample_is_ok($lib, false)))\n",
    );
    assert_eq!(text, format!("42 sample lib\n{} 1099511627776\n8 7\nfalse true\n", 0x1000 + 3 * 16 + 10));
}

#[test]
fn structs_pass_by_value_in_registers_and_return_through_a_block() {
    let text = output_of(
        "structs",
        "$a $[raw::Block] >> raw::alloc(->bytes:sample::Vec2_sizeof())\n\
         $b $[raw::Block] >> raw::alloc(->bytes:sample::Vec2_sizeof())\n\
         sample::Vec2_set_x($a, 0, 3)\nsample::Vec2_set_y($a, 0, 4)\n\
         sample::sample_scale($lib, $b, $a, 2.5)\n\
         say($out, str::format(\"{} {}\\n\", sample::Vec2_get_x($b, 0), sample::Vec2_get_y($b, 0)))\n\
         say($out, str::format(\"{}\\n\", sample::sample_dot($lib, $a, $b)))\n\
         $c $[raw::Block] >> raw::alloc(->bytes:4)\n$d $[raw::Block] >> raw::alloc(->bytes:4)\n\
         sample::Color_set_r($c, 0, 250)\nsample::Color_set_g($c, 0, 1)\nsample::Color_set_b($c, 0, 2)\nsample::Color_set_a($c, 0, 9)\n\
         sample::sample_tint($lib, $d, $c, 10)\n\
         say($out, str::format(\"{} {} {} {}\\n\", sample::Color_get_r($d, 0), sample::Color_get_g($d, 0), sample::Color_get_b($d, 0), sample::Color_get_a($d, 0)))\n",
    );
    assert_eq!(text, "7.5 10\n62.5\n4 11 12 9\n");
}

#[test]
fn large_structs_use_the_memory_class_in_both_directions() {
    let text = output_of(
        "big",
        "$big $[raw::Block] >> raw::alloc(->bytes:sample::Big_sizeof())\n\
         sample::sample_big($lib, $big, 1.5)\n\
         say($out, str::format(\"{} {} {}\\n\", sample::Big_get_a($big, 0), sample::Big_get_b($big, 0), sample::Big_get_c($big, 0)))\n\
         say($out, str::format(\"{}\\n\", sample::sample_big_sum($lib, $big)))\n",
    );
    assert_eq!(text, "1.5 3 4.5\n9\n");
}

#[test]
fn nested_structs_arrays_and_out_parameters() {
    let text = output_of(
        "nested",
        "$r $[raw::Block] >> raw::alloc(->bytes:sample::Rect_sizeof())\n\
         sample::Rect_set_size_x($r, 0, 3)\nsample::Rect_set_size_y($r, 0, 5)\n\
         sample::Rect_set_tags($r, 0, 3, 99)\n\
         $area $[raw::Block] >> raw::alloc(->bytes:4)\n\
         sample::sample_rect_area($lib, $r, $area)\n\
         say($out, str::format(\"{} {} {}\\n\", raw::load(->block:$area, ->offset:0, ->type:\"f32\"), sample::Rect_get_tags($r, 0, 3), sample::Rect_tags()))\n\
         $block_at = 4\n\
         $copy $[raw::Block] >> raw::alloc(->bytes:sample::Rect_sizeof() * 2)\n\
         sample::Rect_set_size_x($copy, sample::Rect_sizeof(), 8)\n\
         say($out, str::format(\"{}\\n\", sample::Rect_get_size_x($copy, sample::Rect_sizeof())))\n",
    );
    assert_eq!(text, "15 99 16\n8\n");
}

#[test]
fn array_accessors_check_their_index() {
    library();
    let dir = project("index", "$r $[raw::Block] >> raw::alloc(->bytes:sample::Rect_sizeof())\n$x = sample::Rect_get_tags($r, 0, 4)\n");
    let (ok, text) = run(&dir);
    assert!(!ok);
    assert!(text.contains("Rect.tags has 4 element(s)"), "{text}");
}

#[test]
fn a_block_that_is_too_small_for_a_struct_is_rejected_before_the_call() {
    library();
    let dir = project(
        "small",
        "$small $[raw::Block] >> raw::alloc(->bytes:4)\n$res $[raw::Block] >> raw::alloc(->bytes:8)\nsample::sample_scale($lib, $res, $small, 1)\n",
    );
    let (ok, text) = run(&dir);
    assert!(!ok);
    assert!(text.contains("block of 4 bytes but the struct needs 8"), "{text}");
}

#[test]
fn wrong_argument_types_are_compile_errors_at_the_call_site() {
    library();
    let dir = project("wrongtype", "$x = sample::sample_add($lib, ->a:\"one\", ->b:2)\n");
    let (ok, text) = run(&dir);
    assert!(!ok);
    assert!(text.contains("a"), "{text}");
    let dir = project("wronglabel", "$x = sample::sample_add($lib, ->count:1, ->b:2)\n");
    let (ok, text) = run(&dir);
    assert!(!ok);
    assert!(text.contains("no parameter labeled `count`"), "{text}");
}

#[test]
fn the_bind_command_writes_a_module_and_summary() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bind-out.f");
    let output = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .arg("bind")
        .arg(header())
        .args(["--name", "smp", "--library", "samplelib", "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("def smp::sample_add($lib $[bridge::Lib], $a $[number], $b $[number]) -> $[number]"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("function(s)"));
    let missing = Command::new(env!("CARGO_BIN_EXE_fabric")).args(["bind", "/nonexistent/none.h"]).output().unwrap();
    assert!(!missing.status.success());
}

#[test]
fn the_preprocessor_handles_conditionals_includes_and_macros() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bind-pre");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inc")).unwrap();
    std::fs::write(dir.join("inc/base.h"), "#pragma once\ntypedef unsigned int word_t;\n#define BASE 7\n").unwrap();
    std::fs::write(
        dir.join("main.h"),
        "#include \"inc/base.h\"\n#include <inc/base.h>\n\
         #define API __attribute__((visibility(\"default\")))\n\
         #define CAT(a, b) a##b\n#define SIZE (BASE * 2 + 1)\n#define NAME CAT(lib, rary)\n\
         #if defined(__linux__) || defined(_WIN32) || defined(__APPLE__)\n#define OS_KNOWN 1\n#else\n#define OS_KNOWN 0\n#endif\n\
         #if SIZE > 100\n#define HUGE 1\n#elif SIZE == 15\n#define EXACT 15\n#else\n#define OTHER 1\n#endif\n\
         #ifdef USER_FLAG\n#define FLAGGED USER_FLAG\n#endif\n\
         API word_t CAT(make_, thing)(word_t a, word_t b);\n\
         enum { A = 1 << 3, B = A | 2, C = (int)3.9 + sizeof(long) };\n\
         struct Packed { char c; int i; } __attribute__((packed));\n",
    )
    .unwrap();
    let options = Options { includes: vec![dir.clone()], system_includes: Vec::new(), defines: vec![("USER_FLAG".into(), "42".into())] };
    let model = cheader::import(&dir.join("main.h"), &options).unwrap();
    let (text, notes) = cheader::generate(&model, "pre", None, "main.h");
    for expected in [
        "def pre::BASE() -> $[number] :: {\n    return 7\n}",
        "def pre::SIZE() -> $[number] :: {\n    return 15\n}",
        "def pre::EXACT() -> $[number] :: {\n    return 15\n}",
        "def pre::FLAGGED() -> $[number] :: {\n    return 42\n}",
        "def pre::OS_KNOWN() -> $[number] :: {\n    return 1\n}",
        "def pre::A() -> $[number] :: {\n    return 8\n}",
        "def pre::B() -> $[number] :: {\n    return 10\n}",
        "def pre::make_thing($lib $[bridge::Lib], $a $[number], $b $[number]) -> $[number]",
        "\"make_thing(u32, u32) -> u32\"",
        "def pre::Packed_sizeof() -> $[number] :: {\n    return 5\n}",
        "def pre::Packed_i() -> $[number] :: {\n    return 1\n}",
    ] {
        assert!(text.contains(expected), "missing {expected}\n{text}\nnotes: {notes:?}");
    }
    assert!(!text.contains("pre::HUGE") && !text.contains("pre::OTHER"));
}

#[test]
fn real_system_headers_import_without_panicking() {
    let Some(header) = ["/usr/include/GL/glxtokens.h", "/usr/include/zlib.h", "/usr/include/stdio.h"].iter().map(PathBuf::from).find(|p| p.is_file()) else {
        return;
    };
    let options = Options { includes: Vec::new(), system_includes: vec![PathBuf::from("/usr/include")], defines: Vec::new() };
    let model = cheader::import(&header, &options).unwrap();
    let (text, notes) = cheader::generate(&model, "sys", None, "system header");
    assert!(!text.is_empty() && !notes.is_empty());
}

#[test]
fn zlib_and_sqlite_work_through_generated_bindings_when_installed() {
    let candidates = |names: &[&str]| -> Option<PathBuf> {
        ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib", "/lib/x86_64-linux-gnu"]
            .iter()
            .flat_map(|dir| names.iter().map(move |name| PathBuf::from(dir).join(name)))
            .find(|path| path.is_file())
    };
    let (Some(zlib), Some(sqlite)) = (candidates(&["libz.so.1", "libz.so"]), candidates(&["libsqlite3.so.0", "libsqlite3.so"])) else {
        return;
    };
    let (zheader, sheader) = (PathBuf::from("/usr/include/zlib.h"), PathBuf::from("/usr/include/sqlite3.h"));
    if !zheader.is_file() || !sheader.is_file() {
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bind-projects").join("realworld");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let system = r#"system = ["/usr/include", "/usr/include/x86_64-linux-gnu"]"#;
    std::fs::write(
        dir.join("Fabric.toml"),
        format!(
            "[package]\nname = \"realworld\"\nversion = \"0.1.0\"\n\n[bindings]\nzlib = {{ header = \"{}\", {system} }}\nsqlite = {{ header = \"{}\", {system} }}\n",
            zheader.display(),
            sheader.display()
        ),
    )
    .unwrap();
    let main = format!(
        "* put io from fabric\n$out $[io::Stdout] >> io::stdout()\n$z $[bridge::Lib] >> bridge::open(->path:\"{}\")\n$q $[bridge::Lib] >> bridge::open(->path:\"{}\")\n\
         def say($sink $[io::Sink], $text $[string]) :: {{\n    emit $sink {{\n        io::push($text)\n    }}\n}}\n\
         $data $[raw::Block] >> raw::alloc(->bytes:32)\nraw::store_text(->block:$data, ->offset:0, ->text:\"hello fabric\")\n\
         say($out, str::format(\"{{}}\\n\", zlib::crc32($z, 0, $data, 12)))\n\
         $slot $[raw::Block] >> raw::alloc(->bytes:8)\n$rc = sqlite::sqlite3_open($q, \":memory:\", $slot)\n$db = raw::load(->block:$slot, ->offset:0, ->type:\"u64\")\n\
         $err $[raw::Block] >> raw::alloc(->bytes:8)\n\
         $rc2 = sqlite::sqlite3_exec($q, $db, \"create table t(x); insert into t values (1),(2),(3);\", 0, 0, $err)\n\
         say($out, str::format(\"{{}} {{}} {{}}\\n\", $rc, $rc2, sqlite::sqlite3_total_changes($q, $db)))\n\
         sqlite::sqlite3_close($q, $db)\n",
        zlib.display(),
        sqlite.display()
    );
    std::fs::write(dir.join("src/main.f"), main).unwrap();
    let (ok, text) = run(&dir);
    assert!(ok, "{text}");
    assert_eq!(text, "533932582\n0 0 3\n");
}
