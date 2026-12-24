use std::path::PathBuf;

use fabric::codec;
use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn sandbox(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("module-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data/sub/deep")).unwrap();
    std::fs::write(dir.join("data/hello.txt"), "hello\nworld\n").unwrap();
    std::fs::write(dir.join("data/sub/a.txt"), "a").unwrap();
    std::fs::write(dir.join("data/sub/deep/b.txt"), "bb").unwrap();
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

fn try_run(name: &str, source: &str) -> Result<(Machine, String), String> {
    let built = build(source);
    let program = built.program.as_ref().unwrap_or_else(|| panic!("{source}\n{:#?}", built.diags.items()));
    let buffer = SharedBuf::new();
    let mut machine = Machine::new(sandbox(name), Box::new(buffer.clone()));
    machine.run_main(program).map_err(|error| error.message)?;
    machine.flush();
    Ok((machine, buffer.contents()))
}

fn run(name: &str, source: &str) -> (Machine, String) {
    try_run(name, source).unwrap_or_else(|error| panic!("{source}\nfailed: {error}"))
}

fn fails(name: &str, source: &str, needle: &str) {
    match try_run(name, source) {
        Ok(_) => panic!("expected a runtime error containing `{needle}` for:\n{source}"),
        Err(message) => assert!(message.contains(needle), "expected `{needle}` in `{message}` for:\n{source}"),
    }
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

fn num(machine: &Machine, name: &str) -> f64 {
    match global(machine, name) {
        Value::Num(n) => n,
        other => panic!("${name} is {other:?}, not a number"),
    }
}

fn text(machine: &Machine, name: &str) -> String {
    match global(machine, name) {
        Value::Text(t) => t.to_string(),
        other => panic!("${name} is {other:?}, not a string"),
    }
}

fn truth(machine: &Machine, name: &str) -> bool {
    match global(machine, name) {
        Value::Bool(b) => b,
        other => panic!("${name} is {other:?}, not a bool"),
    }
}

const OUT: &str = "* put io from fabric\n$out $[io::Stdout] >> io::stdout()\n";

#[test]
fn raw_blocks_store_and_load_every_width() {
    let (m, _) = run(
        "raw-widths",
        "$b $[raw::Block] >> raw::alloc(->bytes:32)\n\
         raw::store(->block:$b, ->offset:0, ->type:\"u8\", ->value:200)\n\
         raw::store(->block:$b, ->offset:1, ->type:\"i8\", ->value:-5)\n\
         raw::store(->block:$b, ->offset:2, ->type:\"u16\", ->value:65535)\n\
         raw::store(->block:$b, ->offset:4, ->type:\"i32\", ->value:-70000)\n\
         raw::store(->block:$b, ->offset:8, ->type:\"f32\", ->value:1.5)\n\
         raw::store(->block:$b, ->offset:16, ->type:\"f64\", ->value:-2.25)\n\
         raw::store(->block:$b, ->offset:24, ->type:\"u64\", ->value:9007199254740991)\n\
         $a = raw::load(->block:$b, ->offset:0, ->type:\"u8\")\n\
         $c = raw::load(->block:$b, ->offset:1, ->type:\"i8\")\n\
         $d = raw::load(->block:$b, ->offset:1, ->type:\"u8\")\n\
         $e = raw::load(->block:$b, ->offset:2, ->type:\"u16\")\n\
         $f = raw::load(->block:$b, ->offset:4, ->type:\"i32\")\n\
         $g = raw::load(->block:$b, ->offset:8, ->type:\"f32\")\n\
         $h = raw::load(->block:$b, ->offset:16, ->type:\"f64\")\n\
         $i = raw::load(->block:$b, ->offset:24, ->type:\"u64\")\n\
         $sz = raw::size(->block:$b)\n\
         raw::free(move $b)\n",
    );
    assert_eq!(num(&m, "a"), 200.0);
    assert_eq!(num(&m, "c"), -5.0);
    assert_eq!(num(&m, "d"), 251.0);
    assert_eq!(num(&m, "e"), 65535.0);
    assert_eq!(num(&m, "f"), -70000.0);
    assert_eq!(num(&m, "g"), 1.5);
    assert_eq!(num(&m, "h"), -2.25);
    assert_eq!(num(&m, "i"), 9007199254740991.0);
    assert_eq!(num(&m, "sz"), 32.0);
}

#[test]
fn raw_endianness_changes_the_byte_layout() {
    let (m, _) = run(
        "raw-endian",
        "$b $[raw::Block] >> raw::alloc(->bytes:8)\n\
         raw::store(->block:$b, ->offset:0, ->type:\"u32\", ->value:16909060, ->endian:\"big\")\n\
         $first = raw::load(->block:$b, ->offset:0, ->type:\"u8\")\n\
         $last = raw::load(->block:$b, ->offset:3, ->type:\"u8\")\n\
         $little = raw::load(->block:$b, ->offset:0, ->type:\"u32\")\n\
         $native = raw::load(->block:$b, ->offset:0, ->type:\"u32\", ->endian:\"native\")\n\
         raw::free(move $b)\n",
    );
    assert_eq!(num(&m, "first"), 1.0);
    assert_eq!(num(&m, "last"), 4.0);
    assert_eq!(num(&m, "little"), 67305985.0);
    assert_eq!(num(&m, "native"), 67305985.0);
}

#[test]
fn raw_access_is_bounds_checked() {
    let head = "$b $[raw::Block] >> raw::alloc(->bytes:8)\n";
    fails("raw-oob1", &format!("{head}raw::load(->block:$b, ->offset:5, ->type:\"u32\")\n"), "outside");
    fails("raw-oob2", &format!("{head}raw::store(->block:$b, ->offset:8, ->type:\"u8\", ->value:1)\n"), "outside");
    fails("raw-oob3", &format!("{head}raw::fill(->block:$b, ->offset:4, ->length:5, ->value:0)\n"), "outside");
    fails("raw-oob4", &format!("{head}raw::load(->block:$b, ->offset:-1, ->type:\"u8\")\n"), "negative");
    fails("raw-type", &format!("{head}raw::load(->block:$b, ->offset:0, ->type:\"u128\")\n"), "unknown type");
    fails("raw-range", &format!("{head}raw::store(->block:$b, ->offset:0, ->type:\"u8\", ->value:256)\n"), "u8");
}

#[test]
fn raw_alloc_validates_size_and_alignment() {
    fails("raw-align", "$b $[raw::Block] >> raw::alloc(->bytes:8, ->align:3)\n", "power of two");
    fails("raw-huge", "$b $[raw::Block] >> raw::alloc(->bytes:1000000000000)\n", "limited");
}

#[test]
fn raw_alloc_zeroes_by_default_and_poisons_on_request() {
    let (m, _) = run(
        "raw-zero-poison",
        "$z $[raw::Block] >> raw::alloc(->bytes:8)\n\
         $p $[raw::Block] >> raw::alloc(->bytes:8, ->zeroed:false)\n\
         $zero = raw::load(->block:$z, ->offset:0, ->type:\"u64\")\n\
         $poison = raw::load(->block:$p, ->offset:0, ->type:\"u8\")\n\
         raw::free(move $z)\n\
         raw::free(move $p)\n",
    );
    assert_eq!(num(&m, "zero"), 0.0);
    assert_eq!(num(&m, "poison"), 165.0);
}

#[test]
fn raw_alignment_is_honored() {
    let (m, _) = run(
        "raw-aligned",
        "$b $[raw::Block] >> raw::alloc(->bytes:64, ->align:64)\n\
         $addr = raw::address(->block:$b)\n\
         $rem = $addr % 64\n\
         raw::free(move $b)\n",
    );
    assert_eq!(num(&m, "rem"), 0.0);
}

#[test]
fn raw_fill_copy_and_text() {
    let (m, _) = run(
        "raw-copy",
        "$a $[raw::Block] >> raw::alloc(->bytes:16)\n\
         $b $[raw::Block] >> raw::alloc(->bytes:16)\n\
         raw::fill(->block:$a, ->offset:0, ->length:16, ->value:7)\n\
         raw::copy(->from:$a, ->from_offset:4, ->to:$b, ->to_offset:8, ->length:4)\n\
         $v = raw::load(->block:$b, ->offset:8, ->type:\"u32\")\n\
         $z = raw::load(->block:$b, ->offset:0, ->type:\"u8\")\n\
         $n = raw::store_text(->block:$a, ->offset:0, ->text:\"héllo\")\n\
         $t = raw::load_text(->block:$a, ->offset:0, ->length:$n)\n\
         raw::free(move $a)\n\
         raw::free(move $b)\n",
    );
    assert_eq!(num(&m, "v"), 117901063.0);
    assert_eq!(num(&m, "z"), 0.0);
    assert_eq!(num(&m, "n"), 6.0);
    assert_eq!(text(&m, "t"), "héllo");
}

#[test]
fn raw_overlapping_copy_is_memmove() {
    let (m, _) = run(
        "raw-memmove",
        "$a $[raw::Block] >> raw::alloc(->bytes:8)\n\
         raw::store(->block:$a, ->offset:0, ->type:\"u8\", ->value:1)\n\
         raw::store(->block:$a, ->offset:1, ->type:\"u8\", ->value:2)\n\
         raw::store(->block:$a, ->offset:2, ->type:\"u8\", ->value:3)\n\
         raw::copy(->from:$a, ->from_offset:0, ->to:$a, ->to_offset:1, ->length:3)\n\
         $x = raw::load(->block:$a, ->offset:1, ->type:\"u8\")\n\
         $y = raw::load(->block:$a, ->offset:2, ->type:\"u8\")\n\
         $z = raw::load(->block:$a, ->offset:3, ->type:\"u8\")\n\
         raw::free(move $a)\n",
    );
    assert_eq!((num(&m, "x"), num(&m, "y"), num(&m, "z")), (1.0, 2.0, 3.0));
}

#[test]
fn raw_blocks_are_move_only_and_a_freed_block_is_unusable() {
    rejects("$b $[raw::Block] >> raw::alloc(->bytes:8)\n$c = $b\n", "E0631");
    rejects("$b $[raw::Block] >> raw::alloc(->bytes:8)\nraw::free($b)\n", "E0632");
    rejects("$b $[raw::Block] >> raw::alloc(->bytes:8)\nraw::free(move $b)\n$n = raw::size(->block:$b)\n", "E0630");
    accepts("$b $[raw::Block] >> raw::alloc(->bytes:8)\n$n = raw::size(->block:$b)\nraw::free(move $b)\n");
}

#[test]
fn raw_arenas_bump_allocate_and_invalidate_on_reset() {
    let (m, _) = run(
        "raw-arena",
        "$ar $[raw::Arena] >> raw::arena(->bytes:256)\n\
         $x $[raw::Block] >> raw::arena_alloc(->arena:$ar, ->bytes:10)\n\
         $y $[raw::Block] >> raw::arena_alloc(->arena:$ar, ->bytes:10, ->align:16)\n\
         raw::store(->block:$y, ->offset:0, ->type:\"u32\", ->value:77)\n\
         $used = raw::arena_used(->arena:$ar)\n\
         $ya = raw::address(->block:$y)\n\
         $yrem = $ya % 16\n\
         $back = raw::load(->block:$y, ->offset:0, ->type:\"u32\")\n\
         raw::arena_reset(->arena:$ar)\n\
         $after = raw::arena_used(->arena:$ar)\n\
         raw::arena_free(move $ar)\n",
    );
    assert!(num(&m, "used") >= 20.0 && num(&m, "used") <= 40.0);
    assert_eq!(num(&m, "yrem"), 0.0);
    assert_eq!(num(&m, "back"), 77.0);
    assert_eq!(num(&m, "after"), 0.0);
}

#[test]
fn raw_arena_blocks_die_with_a_reset() {
    fails(
        "raw-arena-stale",
        "$ar $[raw::Arena] >> raw::arena(->bytes:64)\n\
         $x $[raw::Block] >> raw::arena_alloc(->arena:$ar, ->bytes:8)\n\
         raw::arena_reset(->arena:$ar)\n\
         $v = raw::load(->block:$x, ->offset:0, ->type:\"u8\")\n",
        "reset",
    );
    fails(
        "raw-arena-full",
        "$ar $[raw::Arena] >> raw::arena(->bytes:16)\n\
         $x $[raw::Block] >> raw::arena_alloc(->arena:$ar, ->bytes:32)\n",
        "arena",
    );
    fails(
        "raw-arena-freed",
        "$ar $[raw::Arena] >> raw::arena(->bytes:64)\n\
         $x $[raw::Block] >> raw::arena_alloc(->arena:$ar, ->bytes:8)\n\
         raw::arena_free(move $ar)\n\
         $v = raw::load(->block:$x, ->offset:0, ->type:\"u8\")\n",
        "freed",
    );
}

#[test]
fn raw_bit_operations_respect_their_width() {
    let (m, _) = run(
        "raw-bits",
        "$a = raw::bit_and(->a:12, ->b:10)\n\
         $o = raw::bit_or(->a:12, ->b:10)\n\
         $x = raw::bit_xor(->a:12, ->b:10)\n\
         $n8 = raw::bit_not(->value:15, ->width:8)\n\
         $n32 = raw::bit_not(->value:0)\n\
         $sl = raw::shift_left(->value:129, ->bits:1, ->width:8)\n\
         $sr = raw::shift_right(->value:128, ->bits:3, ->width:8)\n\
         $sa = raw::shift_right(->value:128, ->bits:3, ->width:8, ->arithmetic:true)\n\
         $rl = raw::rotate_left(->value:129, ->bits:1, ->width:8)\n\
         $rr = raw::rotate_right(->value:1, ->bits:1, ->width:8)\n\
         $pc = raw::popcount(->value:255, ->width:16)\n\
         $lz = raw::leading_zeros(->value:1, ->width:16)\n\
         $tz = raw::trailing_zeros(->value:8, ->width:16)\n\
         $bs = raw::byte_swap(->value:305419896, ->width:32)\n\
         $w = raw::wrap(->value:300, ->width:8)\n\
         $ws = raw::wrap(->value:200, ->width:8, ->signed:true)\n\
         $bg = raw::bit_get(->value:5, ->bit:2)\n\
         $bs1 = raw::bit_set(->value:0, ->bit:4)\n\
         $bs0 = raw::bit_set(->value:31, ->bit:0, ->on:false)\n",
    );
    assert_eq!(num(&m, "a"), 8.0);
    assert_eq!(num(&m, "o"), 14.0);
    assert_eq!(num(&m, "x"), 6.0);
    assert_eq!(num(&m, "n8"), 240.0);
    assert_eq!(num(&m, "n32"), 4294967295.0);
    assert_eq!(num(&m, "sl"), 2.0);
    assert_eq!(num(&m, "sr"), 16.0);
    assert_eq!(num(&m, "sa"), -16.0);
    assert_eq!(num(&m, "rl"), 3.0);
    assert_eq!(num(&m, "rr"), 128.0);
    assert_eq!(num(&m, "pc"), 8.0);
    assert_eq!(num(&m, "lz"), 15.0);
    assert_eq!(num(&m, "tz"), 3.0);
    assert_eq!(num(&m, "bs"), 2018915346.0);
    assert_eq!(num(&m, "w"), 44.0);
    assert_eq!(num(&m, "ws"), -56.0);
    assert!(truth(&m, "bg"));
    let (twos, _) = run("bits-twos", "$a = raw::bit_and(->a:-1, ->b:255, ->width:8)\n$b = raw::wrap(->value:-1, ->width:16)\n");
    assert_eq!((num(&twos, "a"), num(&twos, "b")), (255.0, 65535.0));
    assert_eq!(num(&m, "bs1"), 16.0);
    assert_eq!(num(&m, "bs0"), 30.0);
}

#[test]
fn raw_bit_operations_reject_bad_widths_and_values() {
    fails("bits-width", "$a = raw::bit_and(->a:1, ->b:1, ->width:12)\n", "width");
    fails("bits-frac", "$a = raw::bit_and(->a:1.5, ->b:1)\n", "whole");
    fails("bits-big", "$a = raw::bit_and(->a:256, ->b:1, ->width:8)\n", "does not fit");
    fails("bits-small", "$a = raw::bit_and(->a:-129, ->b:1, ->width:8)\n", "does not fit");
    fails("bits-shift", "$a = raw::shift_left(->value:1, ->bits:9, ->width:8)\n", "shift");
}

#[test]
fn host_reports_the_platform() {
    let (m, _) = run(
        "host-info",
        "$os = host::os()\n$arch = host::arch()\n$fam = host::family()\n$pw = host::pointer_width()\n\
         $en = host::endian()\n$cpus = host::cpu_count()\n$pid = host::pid()\n$cwd = host::cwd()\n",
    );
    assert_eq!(text(&m, "os"), std::env::consts::OS);
    assert_eq!(text(&m, "arch"), std::env::consts::ARCH);
    assert_eq!(text(&m, "fam"), std::env::consts::FAMILY);
    assert_eq!(num(&m, "pw"), (usize::BITS) as f64);
    assert_eq!(text(&m, "en"), if cfg!(target_endian = "little") { "little" } else { "big" });
    assert!(num(&m, "cpus") >= 1.0);
    assert_eq!(num(&m, "pid"), std::process::id() as f64);
    assert!(!text(&m, "cwd").is_empty());
}

#[test]
fn host_arguments_come_from_the_machine() {
    let built = build("$n = host::arg_count()\n$first = host::arg(->index:0)\n$missing = host::arg(->index:9)\n$prog = host::program()\n");
    let program = built.program.as_ref().unwrap();
    let mut machine = Machine::new(sandbox("host-args"), Box::new(SharedBuf::new()));
    machine.state.args = vec!["alpha".into(), "beta".into()];
    machine.state.program = "demo.f".into();
    machine.run_main(program).unwrap();
    assert_eq!(num(&machine, "n"), 2.0);
    assert_eq!(text(&machine, "first"), "alpha");
    assert_eq!(global(&machine, "missing"), Value::Nil);
    assert_eq!(text(&machine, "prog"), "demo.f");
}

#[test]
fn host_environment_is_a_per_machine_overlay() {
    unsafe { std::env::set_var("FABRIC_MODULE_TEST_BASE", "from-process") };
    let (m, _) = run(
        "host-env",
        "$base = host::env(->name:\"FABRIC_MODULE_TEST_BASE\")\n\
         host::env_set(->name:\"FABRIC_MODULE_TEST_NEW\", ->value:\"overlay\")\n\
         $new = host::env(->name:\"FABRIC_MODULE_TEST_NEW\")\n\
         host::env_set(->name:\"FABRIC_MODULE_TEST_BASE\", ->value:\"shadowed\")\n\
         $shadow = host::env(->name:\"FABRIC_MODULE_TEST_BASE\")\n\
         host::env_remove(->name:\"FABRIC_MODULE_TEST_BASE\")\n\
         $gone = host::env(->name:\"FABRIC_MODULE_TEST_BASE\")\n\
         $names = host::env_names()\n\
         $absent = host::env(->name:\"FABRIC_MODULE_TEST_NOPE\")\n",
    );
    assert_eq!(text(&m, "base"), "from-process");
    assert_eq!(text(&m, "new"), "overlay");
    assert_eq!(text(&m, "shadow"), "shadowed");
    assert_eq!(global(&m, "gone"), Value::Nil);
    assert_eq!(global(&m, "absent"), Value::Nil);
    assert!(text(&m, "names").contains("FABRIC_MODULE_TEST_NEW"));
    assert_eq!(std::env::var("FABRIC_MODULE_TEST_BASE").unwrap(), "from-process");
    assert!(std::env::var("FABRIC_MODULE_TEST_NEW").is_err());
}

#[test]
fn host_exit_stops_the_program_with_a_code() {
    let built = build("$a = 1\nhost::exit(->code:7)\n$a = 2\n");
    let program = built.program.as_ref().unwrap();
    let mut machine = Machine::new(sandbox("host-exit"), Box::new(SharedBuf::new()));
    let error = machine.run_main(program).unwrap_err();
    assert_eq!(error.exit, Some(7));
    assert_eq!(num(&machine, "a"), 1.0);
}

#[test]
fn console_writes_to_the_machine_output() {
    let (_, out) = run("console-write", "console::write(->text:\"plain\\n\")\nconsole::write(->text:\"err\\n\", ->stream:\"stderr\")\n");
    assert_eq!(out, "plain\n");
    fails("console-bad", "console::write(->text:\"x\", ->stream:\"nowhere\")\n", "stream");
}

#[test]
fn clock_is_monotonic_and_sleep_waits() {
    let (m, _) = run(
        "clock",
        "$t0 = clock::monotonic_ns()\n\
         clock::sleep(->milliseconds:20)\n\
         $t1 = clock::monotonic_ns()\n\
         $ms = clock::elapsed_ms(->since_ns:$t0)\n\
         $dt = clock::delta_seconds(->previous_ns:$t0)\n\
         $dl = clock::deadline(->milliseconds:60000)\n\
         $ex = clock::expired(->deadline_ns:$dl)\n\
         $past = clock::expired(->deadline_ns:$t0)\n\
         $wall = clock::wall_ms()\n",
    );
    assert!(num(&m, "t1") > num(&m, "t0"));
    assert!(num(&m, "ms") >= 20.0);
    assert!(num(&m, "dt") >= 0.02);
    assert!(!truth(&m, "ex"));
    assert!(truth(&m, "past"));
    assert!(num(&m, "wall") > 1.6e12);
    fails("clock-neg", "clock::sleep(->milliseconds:-1)\n", "negative");
}

#[test]
fn calc_functions_match_the_standard_library() {
    let (m, _) = run(
        "calc",
        "$s = calc::sin(->value:0)\n$c = calc::cos(->value:0)\n$at = calc::atan2(->y:1, ->x:1)\n\
         $r = calc::sqrt(->value:2)\n$p = calc::pow(->base:2, ->exponent:10)\n\
         $cl = calc::clamp(->value:15, ->low:0, ->high:10)\n$cl2 = calc::clamp(->value:-3, ->low:0, ->high:10)\n\
         $lp = calc::lerp(->from:10, ->to:20, ->t:0.25)\n$il = calc::inverse_lerp(->from:10, ->to:20, ->value:15)\n\
         $ss = calc::smoothstep(->edge0:0, ->edge1:1, ->value:0.5)\n$hy = calc::hypot(->x:3, ->y:4)\n\
         $fl = calc::floor(->value:-1.5)\n$ce = calc::ceil(->value:-1.5)\n$ro = calc::round(->value:2.5)\n\
         $tr = calc::trunc(->value:-1.7)\n$fr = calc::fract(->value:1.25)\n$ab = calc::abs(->value:-4)\n\
         $sg = calc::sign(->value:-9)\n$mn = calc::min(->a:3, ->b:2)\n$mx = calc::max(->a:3, ->b:2)\n\
         $lg = calc::log(->value:8, ->base:2)\n$rad = calc::radians(->degrees:180)\n$pi = calc::pi()\n\
         $nan = calc::is_nan(->value:calc::nan())\n$inf = calc::infinity()\n",
    );
    assert_eq!(num(&m, "s"), 0.0);
    assert_eq!(num(&m, "c"), 1.0);
    assert!((num(&m, "at") - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
    assert!((num(&m, "r") - 2f64.sqrt()).abs() < 1e-12);
    assert_eq!(num(&m, "p"), 1024.0);
    assert_eq!(num(&m, "cl"), 10.0);
    assert_eq!(num(&m, "cl2"), 0.0);
    assert_eq!(num(&m, "lp"), 12.5);
    assert_eq!(num(&m, "il"), 0.5);
    assert_eq!(num(&m, "ss"), 0.5);
    assert_eq!(num(&m, "hy"), 5.0);
    assert_eq!(num(&m, "fl"), -2.0);
    assert_eq!(num(&m, "ce"), -1.0);
    assert_eq!(num(&m, "ro"), 3.0);
    assert_eq!(num(&m, "tr"), -1.0);
    assert_eq!(num(&m, "fr"), 0.25);
    assert_eq!(num(&m, "ab"), 4.0);
    assert_eq!(num(&m, "sg"), -1.0);
    assert_eq!(num(&m, "mn"), 2.0);
    assert_eq!(num(&m, "mx"), 3.0);
    assert!((num(&m, "lg") - 3.0).abs() < 1e-12);
    assert!((num(&m, "rad") - std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(num(&m, "pi"), std::f64::consts::PI);
    assert!(truth(&m, "nan"));
    assert!(num(&m, "inf").is_infinite());
}

#[test]
fn calc_clamp_rejects_an_inverted_range() {
    fails("calc-clamp", "$c = calc::clamp(->value:1, ->low:5, ->high:2)\n", "low");
}

#[test]
fn calc_rng_is_deterministic_for_a_seed() {
    let program = "$r $[calc::Rng] >> calc::rng(->seed:42)\n\
         $a = calc::rng_float(->rng:$r)\n$b = calc::rng_int(->rng:$r, ->low:10, ->high:20)\n\
         $c = calc::rng_bool(->rng:$r, ->chance:1)\n$d = calc::rng_bool(->rng:$r, ->chance:0)\n\
         calc::rng_free(move $r)\n";
    let (first, _) = run("rng-1", program);
    let (second, _) = run("rng-2", program);
    assert_eq!(num(&first, "a"), num(&second, "a"));
    assert_eq!(num(&first, "b"), num(&second, "b"));
    assert!((0.0..1.0).contains(&num(&first, "a")));
    assert!((10.0..=20.0).contains(&num(&first, "b")));
    assert!(truth(&first, "c"));
    assert!(!truth(&first, "d"));
}

#[test]
fn calc_rng_seeds_diverge_and_cover_the_range() {
    let (m, _) = run(
        "rng-range",
        "$r $[calc::Rng] >> calc::rng(->seed:1)\n$q $[calc::Rng] >> calc::rng(->seed:2)\n\
         $x = calc::rng_float(->rng:$r)\n$y = calc::rng_float(->rng:$q)\n\
         $lo = 99\n$hi = 0\n$i = 0\n\
         while $i < 500 :: {\n\
             $v = calc::rng_int(->rng:$r, ->low:0, ->high:9)\n\
             if $v < $lo :: $lo = $v\n\
             if $v > $hi :: $hi = $v\n\
             $i++\n\
         }\n\
         calc::rng_free(move $r)\ncalc::rng_free(move $q)\n",
    );
    assert_ne!(num(&m, "x"), num(&m, "y"));
    assert_eq!(num(&m, "lo"), 0.0);
    assert_eq!(num(&m, "hi"), 9.0);
    fails("rng-bad", "$r $[calc::Rng] >> calc::rng(->seed:1)\n$v = calc::rng_int(->rng:$r, ->low:5, ->high:1)\n", "low");
}

#[test]
fn path_functions_work_on_slash_paths() {
    let (m, _) = run(
        "path",
        "$j = path::join(->left:\"a/b\", ->right:\"c.txt\")\n$p = path::parent(->path:\"a/b/c.txt\")\n\
         $f = path::file_name(->path:\"a/b/c.txt\")\n$s = path::stem(->path:\"a/b/c.tar.gz\")\n\
         $e = path::extension(->path:\"a/b/c.tar.gz\")\n$w = path::with_extension(->path:\"a/b/c.txt\", ->extension:\"md\")\n\
         $n = path::normalize(->path:\"a/./b/../c\")\n$abs = path::is_absolute(->path:\"/x\")\n$rel = path::is_absolute(->path:\"x\")\n\
         $cs = path::components(->path:\"a/b/c\")\n$jabs = path::join(->left:\"a\", ->right:\"/z\")\n",
    );
    assert_eq!(text(&m, "j"), "a/b/c.txt");
    assert_eq!(text(&m, "p"), "a/b");
    assert_eq!(text(&m, "f"), "c.txt");
    assert_eq!(text(&m, "s"), "c.tar");
    assert_eq!(text(&m, "e"), "gz");
    assert_eq!(text(&m, "w"), "a/b/c.md");
    assert_eq!(text(&m, "n"), "a/c");
    assert!(truth(&m, "abs"));
    assert!(!truth(&m, "rel"));
    assert_eq!(text(&m, "cs"), "a\nb\nc");
    assert_eq!(text(&m, "jabs"), "/z");
}

#[test]
fn str_utilities_are_utf8_aware() {
    let (m, _) = run(
        "str",
        "$bytes = str::length_bytes(->text:\"héllo\")\n$chars = str::length_chars(->text:\"héllo\")\n\
         $sl = str::slice(->text:\"héllo\", ->start:1, ->stop:3)\n$fi = str::find(->text:\"héllo\", ->needle:\"llo\")\n\
         $nf = str::find(->text:\"abc\", ->needle:\"z\")\n$co = str::contains(->text:\"abc\", ->needle:\"bc\")\n\
         $sw = str::starts_with(->text:\"abc\", ->prefix:\"ab\")\n$ew = str::ends_with(->text:\"abc\", ->suffix:\"bc\")\n\
         $rp = str::replace(->text:\"a-b-c\", ->from:\"-\", ->to:\"+\")\n$up = str::upper(->text:\"straße\")\n\
         $lo = str::lower(->text:\"ÀB\")\n$tr = str::trim(->text:\"  x  \")\n$ts = str::trim_start(->text:\"  x \")\n\
         $te = str::trim_end(->text:\" x  \")\n$rpt = str::repeat(->text:\"ab\", ->count:3)\n$rv = str::reverse(->text:\"héy\")\n\
         $ca = str::char_at(->text:\"héy\", ->index:1)\n$cp = str::codepoint(->text:\"héy\", ->index:1)\n\
         $fc = str::from_codepoint(->codepoint:233)\n$cmp = str::compare(->a:\"a\", ->b:\"b\")\n\
         $fn = str::from_number(->value:3.14159, ->decimals:2)\n$fn2 = str::from_number(->value:42)\n\
         $tn = str::to_number(->text:\"12.5\")\n$bad = str::to_number(->text:\"nope\")\n$hx = str::hex(->value:255, ->width:4)\n",
    );
    assert_eq!(num(&m, "bytes"), 6.0);
    assert_eq!(num(&m, "chars"), 5.0);
    assert_eq!(text(&m, "sl"), "él");
    assert_eq!(num(&m, "fi"), 2.0);
    assert_eq!(num(&m, "nf"), -1.0);
    assert!(truth(&m, "co") && truth(&m, "sw") && truth(&m, "ew"));
    assert_eq!(text(&m, "rp"), "a+b+c");
    assert_eq!(text(&m, "up"), "STRASSE");
    assert_eq!(text(&m, "lo"), "àb");
    assert_eq!(text(&m, "tr"), "x");
    assert_eq!(text(&m, "ts"), "x ");
    assert_eq!(text(&m, "te"), " x");
    assert_eq!(text(&m, "rpt"), "ababab");
    assert_eq!(text(&m, "rv"), "yéh");
    assert_eq!(text(&m, "ca"), "é");
    assert_eq!(num(&m, "cp"), 233.0);
    assert_eq!(text(&m, "fc"), "é");
    assert_eq!(num(&m, "cmp"), -1.0);
    assert_eq!(text(&m, "fn"), "3.14");
    assert_eq!(text(&m, "fn2"), "42");
    assert_eq!(num(&m, "tn"), 12.5);
    assert_eq!(global(&m, "bad"), Value::Nil);
    assert_eq!(text(&m, "hx"), "00ff");
}

#[test]
fn str_format_supports_positions_precision_and_padding() {
    let (m, _) = run(
        "str-format",
        "$a = str::format(\"{} and {}\", \"x\", 2)\n$b = str::format(\"{1}{0}\", \"a\", \"b\")\n\
         $c = str::format(\"{:.2}\", 3.14159)\n$d = str::format(\"{:x}|{:X}|{:b}\", 255, 255, 5)\n\
         $e = str::format(\"[{:>5}]\", \"ab\")\n$f = str::format(\"[{:<5}]\", \"ab\")\n$g = str::format(\"[{:^6}]\", \"ab\")\n\
         $h = str::format(\"[{:05}]\", 42)\n$i = str::format(\"[{:*>4}]\", 7)\n$j = str::format(\"{{}}\")\n\
         $k = str::format(\"{}\", true)\n",
    );
    assert_eq!(text(&m, "a"), "x and 2");
    assert_eq!(text(&m, "b"), "ba");
    assert_eq!(text(&m, "c"), "3.14");
    assert_eq!(text(&m, "d"), "ff|FF|101");
    assert_eq!(text(&m, "e"), "[   ab]");
    assert_eq!(text(&m, "f"), "[ab   ]");
    assert_eq!(text(&m, "g"), "[  ab  ]");
    assert_eq!(text(&m, "h"), "[00042]");
    assert_eq!(text(&m, "i"), "[***7]");
    assert_eq!(text(&m, "j"), "{}");
    assert_eq!(text(&m, "k"), "true");
    fails("fmt-few", "$a = str::format(\"{} {}\", 1)\n", "argument");
    fails("fmt-bad", "$a = str::format(\"{:q}\", 1)\n", "format");
}

#[test]
fn str_split_and_join_use_lists() {
    let (m, _) = run(
        "str-split",
        "$l $[list::List] >> str::split(->text:\"a,b,,c\", ->separator:\",\")\n\
         $n = list::length(->list:$l)\n$second = list::get(->list:$l, ->index:1)\n$empty = list::get(->list:$l, ->index:2)\n\
         $j = str::join(->list:$l, ->separator:\"|\")\n list::free(move $l)\n",
    );
    assert_eq!(num(&m, "n"), 4.0);
    assert_eq!(text(&m, "second"), "b");
    assert_eq!(text(&m, "empty"), "");
    assert_eq!(text(&m, "j"), "a|b||c");
}

#[test]
fn json_queries_documents_by_path() {
    let doc = "{\\\"name\\\":\\\"fab\\\",\\\"tags\\\":[\\\"x\\\",\\\"y\\\"],\\\"n\\\":{\\\"v\\\":2.5,\\\"ok\\\":true,\\\"z\\\":null}}";
    let (m, _) = run(
        "json",
        &format!(
            "$d = \"{doc}\"\n$valid = json::valid(->text:$d)\n$bad = json::valid(->text:\"{{oops\")\n\
             $name = json::get(->text:$d, ->path:\"name\")\n$tag = json::get(->text:$d, ->path:\"tags[1]\")\n\
             $v = json::get(->text:$d, ->path:\"n.v\")\n$ok = json::get(->text:$d, ->path:\"n.ok\")\n\
             $z = json::get(->text:$d, ->path:\"n.z\")\n$miss = json::has(->text:$d, ->path:\"nope\")\n$hit = json::has(->text:$d, ->path:\"tags[0]\")\n\
             $len = json::length(->text:$d, ->path:\"tags\")\n$keys = json::keys(->text:$d)\n\
             $q = json::quote(->text:\"a\\\"b\")\n$min = json::minify(->text:\"{{ \\\"a\\\" : 1 }}\")\n\
             $pretty = json::pretty(->text:\"{{\\\"a\\\":1}}\", ->indent:2)\n"
        ),
    );
    assert!(truth(&m, "valid"));
    assert!(!truth(&m, "bad"));
    assert_eq!(text(&m, "name"), "fab");
    assert_eq!(text(&m, "tag"), "y");
    assert_eq!(num(&m, "v"), 2.5);
    assert!(truth(&m, "ok"));
    assert_eq!(global(&m, "z"), Value::Nil);
    assert!(!truth(&m, "miss") && truth(&m, "hit"));
    assert_eq!(num(&m, "len"), 2.0);
    assert_eq!(text(&m, "keys"), "n\nname\ntags");
    assert_eq!(text(&m, "q"), "\"a\\\"b\"");
    assert_eq!(text(&m, "min"), "{\"a\":1}");
    assert_eq!(text(&m, "pretty"), "{\n  \"a\": 1\n}");
}

#[test]
fn lists_support_the_vector_operations() {
    let (m, _) = run(
        "list",
        "$l $[list::List] >> list::new()\n\
         list::push(->list:$l, ->value:3)\nlist::push(->list:$l, ->value:1)\nlist::push(->list:$l, ->value:2)\n\
         list::insert(->list:$l, ->index:0, ->value:9)\n\
         $len = list::length(->list:$l)\n$g = list::get(->list:$l, ->index:0)\n\
         list::set(->list:$l, ->index:1, ->value:30)\n$has = list::contains(->list:$l, ->value:30)\n\
         $idx = list::index_of(->list:$l, ->value:2)\n$miss = list::index_of(->list:$l, ->value:77)\n\
         $rm = list::remove(->list:$l, ->index:0)\n$pp = list::pop(->list:$l)\n\
         list::push(->list:$l, ->value:5)\nlist::sort(->list:$l)\n$first = list::get(->list:$l, ->index:0)\n\
         list::reverse(->list:$l)\n$rfirst = list::get(->list:$l, ->index:0)\n\
         $s $[list::List] >> list::slice(->list:$l, ->start:0, ->stop:2)\n$slen = list::length(->list:$s)\n\
         list::extend(->list:$l, ->other:$s)\n$elen = list::length(->list:$l)\n\
         list::clear(->list:$l)\n$clen = list::length(->list:$l)\n$none = list::pop(->list:$l)\n\
         list::free(move $s)\nlist::free(move $l)\n",
    );
    assert_eq!(num(&m, "len"), 4.0);
    assert_eq!(num(&m, "g"), 9.0);
    assert!(truth(&m, "has"));
    assert_eq!(num(&m, "idx"), 3.0);
    assert_eq!(num(&m, "miss"), -1.0);
    assert_eq!(num(&m, "rm"), 9.0);
    assert_eq!(num(&m, "pp"), 2.0);
    assert_eq!(num(&m, "first"), 1.0);
    assert_eq!(num(&m, "rfirst"), 30.0);
    assert_eq!(num(&m, "slen"), 2.0);
    assert_eq!(num(&m, "elen"), 5.0);
    assert_eq!(num(&m, "clen"), 0.0);
    assert_eq!(global(&m, "none"), Value::Nil);
}

#[test]
fn lists_check_indexes_and_keep_only_storable_values() {
    fails("list-oob", "$l $[list::List] >> list::new()\n$v = list::get(->list:$l, ->index:0)\n", "index");
    fails("list-neg", "$l $[list::List] >> list::new()\nlist::push(->list:$l, ->value:1)\n$v = list::get(->list:$l, ->index:-1)\n", "index");
    fails(
        "list-store-cap",
        "$l $[list::List] >> list::new()\n$b $[raw::Block] >> raw::alloc(->bytes:8)\nlist::push(->list:$l, ->value:$b)\n",
        "cannot be stored",
    );
}

#[test]
fn containers_hold_only_plain_values() {
    fails(
        "list-nested",
        "$outer $[list::List] >> list::new()\n$inner $[list::List] >> list::new()\nlist::push(->list:$outer, ->value:$inner)\n",
        "cannot be stored",
    );
}

#[test]
fn maps_are_ordered_by_key() {
    let (m, _) = run(
        "map",
        "$mp $[map::Map] >> map::new()\n\
         map::set(->map:$mp, ->key:\"b\", ->value:2)\nmap::set(->map:$mp, ->key:\"a\", ->value:1)\nmap::set(->map:$mp, ->key:\"c\", ->value:\"x\")\n\
         $n = map::length(->map:$mp)\n$a = map::get(->map:$mp, ->key:\"a\")\n$miss = map::get(->map:$mp, ->key:\"zz\")\n\
         $has = map::has(->map:$mp, ->key:\"b\")\n$rm = map::remove(->map:$mp, ->key:\"b\")\n$has2 = map::has(->map:$mp, ->key:\"b\")\n\
         $ks $[list::List] >> map::keys(->map:$mp)\n$k0 = list::get(->list:$ks, ->index:0)\n$k1 = list::get(->list:$ks, ->index:1)\n$kn = list::length(->list:$ks)\n\
         map::set(->map:$mp, ->key:\"a\", ->value:10)\n$a2 = map::get(->map:$mp, ->key:\"a\")\nmap::clear(->map:$mp)\n$cn = map::length(->map:$mp)\n",
    );
    assert_eq!(num(&m, "n"), 3.0);
    assert_eq!(num(&m, "a"), 1.0);
    assert_eq!(global(&m, "miss"), Value::Nil);
    assert!(truth(&m, "has"));
    assert_eq!(num(&m, "rm"), 2.0);
    assert!(!truth(&m, "has2"));
    assert_eq!((text(&m, "k0"), text(&m, "k1"), num(&m, "kn")), ("a".into(), "c".into(), 2.0));
    assert_eq!(num(&m, "a2"), 10.0);
    assert_eq!(num(&m, "cn"), 0.0);
}

#[test]
fn sets_hold_unique_scalars() {
    let (m, _) = run(
        "set",
        "$s $[set::Set] >> set::new()\n\
         $a1 = set::add(->set:$s, ->value:5)\n$a2 = set::add(->set:$s, ->value:5)\n$a3 = set::add(->set:$s, ->value:\"five\")\n\
         $a4 = set::add(->set:$s, ->value:0)\n$a5 = set::add(->set:$s, ->value:-0)\n\
         $n = set::length(->set:$s)\n$has = set::has(->set:$s, ->value:\"five\")\n$no = set::has(->set:$s, ->value:6)\n\
         $rm = set::remove(->set:$s, ->value:5)\n$rm2 = set::remove(->set:$s, ->value:5)\n\
         $vs $[list::List] >> set::values(->set:$s)\n$vn = list::length(->list:$vs)\nset::clear(->set:$s)\n$cn = set::length(->set:$s)\n",
    );
    assert!(truth(&m, "a1") && !truth(&m, "a2") && truth(&m, "a3") && truth(&m, "a4") && !truth(&m, "a5"));
    assert_eq!(num(&m, "n"), 3.0);
    assert!(truth(&m, "has") && !truth(&m, "no"));
    assert!(truth(&m, "rm") && !truth(&m, "rm2"));
    assert_eq!(num(&m, "vn"), 2.0);
    assert_eq!(num(&m, "cn"), 0.0);
}

#[test]
fn queues_work_from_both_ends() {
    let (m, _) = run(
        "queue",
        "$q $[queue::Queue] >> queue::new()\n\
         queue::push_back(->queue:$q, ->value:1)\nqueue::push_back(->queue:$q, ->value:2)\nqueue::push_front(->queue:$q, ->value:0)\n\
         $n = queue::length(->queue:$q)\n$pf = queue::peek_front(->queue:$q)\n$pb = queue::peek_back(->queue:$q)\n\
         $f = queue::pop_front(->queue:$q)\n$b = queue::pop_back(->queue:$q)\n$left = queue::length(->queue:$q)\n\
         queue::clear(->queue:$q)\n$empty = queue::pop_front(->queue:$q)\n$epeek = queue::peek_back(->queue:$q)\nqueue::free(move $q)\n",
    );
    assert_eq!(num(&m, "n"), 3.0);
    assert_eq!((num(&m, "pf"), num(&m, "pb")), (0.0, 2.0));
    assert_eq!((num(&m, "f"), num(&m, "b")), (0.0, 2.0));
    assert_eq!(num(&m, "left"), 1.0);
    assert_eq!(global(&m, "empty"), Value::Nil);
    assert_eq!(global(&m, "epeek"), Value::Nil);
}

#[test]
fn freed_containers_are_rejected_at_compile_time_and_runtime() {
    rejects("$l $[list::List] >> list::new()\nlist::free(move $l)\n$n = list::length(->list:$l)\n", "E0630");
    rejects("$m $[map::Map] >> map::new()\n$n = $m\n", "E0631");
    rejects("$q $[queue::Queue] >> queue::new()\nqueue::free($q)\n", "E0632");
}

#[test]
fn fs_walk_size_and_modified_see_the_tree() {
    let (m, _) = run(
        "fs-walk",
        "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n\
         $all = fs::walk($dir, \".\")\n$sub = fs::walk($dir, \"sub\")\n$sz = fs::size($dir, \"sub/deep/b.txt\")\n\
         $mt = fs::modified($dir, \"hello.txt\")\nfs::close(move $dir)\n",
    );
    assert_eq!(text(&m, "all"), "hello.txt\nsub/\nsub/a.txt\nsub/deep/\nsub/deep/b.txt");
    assert_eq!(text(&m, "sub"), "a.txt\ndeep/\ndeep/b.txt");
    assert_eq!(num(&m, "sz"), 2.0);
    assert!(num(&m, "mt") > 1.0e9);
    fails("fs-walk-escape", "$dir $[fs::Dir] >> fs::open(->path:\"data/sub\")\n$x = fs::walk($dir, \"..\")\n", "..");
    fails("fs-walk-file", "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n$x = fs::walk($dir, \"hello.txt\")\n", "not a directory");
}

#[test]
fn streams_read_lines_text_and_seek() {
    let (m, _) = run(
        "stream-read",
        "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n\
         $s $[fs::Stream] >> fs::open_stream($dir, \"hello.txt\")\n\
         $l1 = stream::read_line(->stream:$s)\n$pos = stream::position(->stream:$s)\n$l2 = stream::read_line(->stream:$s)\n$eof = stream::read_line(->stream:$s)\n\
         $back = stream::seek(->stream:$s, ->position:2)\n$t = stream::read_text(->stream:$s, ->max_bytes:3)\n\
         $end = stream::seek(->stream:$s, ->position:1, ->from:\"end\")\n$last = stream::read_text(->stream:$s, ->max_bytes:10)\n\
         stream::close(move $s)\nfs::close(move $dir)\n",
    );
    assert_eq!(text(&m, "l1"), "hello");
    assert_eq!(num(&m, "pos"), 6.0);
    assert_eq!(text(&m, "l2"), "world");
    assert_eq!(global(&m, "eof"), Value::Nil);
    assert_eq!(num(&m, "back"), 2.0);
    assert_eq!(text(&m, "t"), "llo");
    assert_eq!(num(&m, "end"), 11.0);
    assert_eq!(text(&m, "last"), "\n");
}

#[test]
fn streams_write_append_and_move_blocks() {
    let (m, _) = run(
        "stream-write",
        "$dir $[fs::Dir] >> fs::open(->path:\"data\", ->write:true)\n\
         $w $[fs::Stream] >> fs::open_stream($dir, \"out.txt\", ->mode:\"write\")\n\
         $n = stream::write_text(->stream:$w, ->text:\"abc\")\nstream::flush(->stream:$w)\nstream::close(move $w)\n\
         $ap $[fs::Stream] >> fs::open_stream($dir, \"out.txt\", ->mode:\"append\")\nstream::write_text(->stream:$ap, ->text:\"def\")\nstream::close(move $ap)\n\
         $blk $[raw::Block] >> raw::alloc(->bytes:8)\n\
         $r $[fs::Stream] >> fs::open_stream($dir, \"out.txt\")\n$got = stream::read_block(->stream:$r, ->block:$blk, ->offset:1, ->length:6)\n\
         $b0 = raw::load(->block:$blk, ->offset:1, ->type:\"u8\")\nstream::close(move $r)\n\
         $w2 $[fs::Stream] >> fs::open_stream($dir, \"bin.dat\", ->mode:\"write\")\n$put = stream::write_block(->stream:$w2, ->block:$blk, ->offset:1, ->length:6)\nstream::close(move $w2)\n\
         $size = fs::size($dir, \"bin.dat\")\n$content = fs::read($dir, \"out.txt\")\nraw::free(move $blk)\nfs::close(move $dir)\n",
    );
    assert_eq!(num(&m, "n"), 3.0);
    assert_eq!(text(&m, "content"), "abcdef");
    assert_eq!(num(&m, "got"), 6.0);
    assert_eq!(num(&m, "b0"), 97.0);
    assert_eq!(num(&m, "put"), 6.0);
    assert_eq!(num(&m, "size"), 6.0);
}

#[test]
fn streams_respect_the_directory_capability() {
    fails("stream-ro", "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n$s $[fs::Stream] >> fs::open_stream($dir, \"x.txt\", ->mode:\"write\")\n", "read-only");
    fails("stream-escape", "$dir $[fs::Dir] >> fs::open(->path:\"data/sub\")\n$s $[fs::Stream] >> fs::open_stream($dir, \"../hello.txt\")\n", "..");
    fails("stream-mode", "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n$s $[fs::Stream] >> fs::open_stream($dir, \"hello.txt\", ->mode:\"fly\")\n", "mode");
    fails("stream-write-on-read", "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n$s $[fs::Stream] >> fs::open_stream($dir, \"hello.txt\")\n$n = stream::write_text(->stream:$s, ->text:\"x\")\n", "read");
}

#[test]
fn wire_resolves_names_and_loops_back_over_tcp() {
    let (m, _) = run(
        "wire-tcp",
        "$ip = wire::resolve(->host:\"localhost\")\n\
         $srv $[wire::Socket] >> wire::tcp_listen(->host:\"127.0.0.1\", ->port:0)\n\
         $port = wire::local_port(->socket:$srv)\n\
         $cli $[wire::Socket] >> wire::tcp_connect(->host:\"127.0.0.1\", ->port:$port)\n\
         $conn $[wire::Socket] >> wire::accept(->listener:$srv, ->timeout_ms:2000)\n\
         $sent = wire::send(->socket:$cli, ->text:\"ping\")\n\
         $got = wire::recv(->socket:$conn, ->max_bytes:16, ->timeout_ms:2000)\n\
         wire::send(->socket:$conn, ->text:\"pong\")\n\
         $back = wire::recv(->socket:$cli, ->max_bytes:16, ->timeout_ms:2000)\n\
         wire::close(move $cli)\n\
         $eof = wire::recv(->socket:$conn, ->max_bytes:16, ->timeout_ms:2000)\n\
         wire::close(move $conn)\nwire::close(move $srv)\n",
    );
    assert!(text(&m, "ip").contains('.') || text(&m, "ip").contains(':'));
    assert!(num(&m, "port") > 0.0);
    assert_eq!(num(&m, "sent"), 4.0);
    assert_eq!(text(&m, "got"), "ping");
    assert_eq!(text(&m, "back"), "pong");
    assert_eq!(text(&m, "eof"), "");
}

#[test]
fn wire_tcp_blocks_move_bytes_between_raw_memory() {
    let (m, _) = run(
        "wire-block",
        "$srv $[wire::Socket] >> wire::tcp_listen(->host:\"127.0.0.1\", ->port:0)\n\
         $cli $[wire::Socket] >> wire::tcp_connect(->host:\"127.0.0.1\", ->port:wire::local_port(->socket:$srv))\n\
         $conn $[wire::Socket] >> wire::accept(->listener:$srv, ->timeout_ms:2000)\n\
         $out $[raw::Block] >> raw::alloc(->bytes:4)\n$in $[raw::Block] >> raw::alloc(->bytes:8)\n\
         raw::store(->block:$out, ->offset:0, ->type:\"u32\", ->value:3735928559, ->endian:\"big\")\n\
         $sent = wire::send_block(->socket:$cli, ->block:$out, ->offset:0, ->length:4)\n\
         $got = wire::recv_block(->socket:$conn, ->block:$in, ->offset:2, ->length:4, ->timeout_ms:2000)\n\
         $v = raw::load(->block:$in, ->offset:2, ->type:\"u32\", ->endian:\"big\")\n\
         raw::free(move $out)\nraw::free(move $in)\nwire::close(move $cli)\nwire::close(move $conn)\nwire::close(move $srv)\n",
    );
    assert_eq!((num(&m, "sent"), num(&m, "got")), (4.0, 4.0));
    assert_eq!(num(&m, "v"), 3735928559.0);
}

#[test]
fn wire_udp_round_trips_and_reports_the_sender() {
    let (m, _) = run(
        "wire-udp",
        "$a $[wire::Socket] >> wire::udp_bind(->host:\"127.0.0.1\", ->port:0)\n\
         $b $[wire::Socket] >> wire::udp_bind(->host:\"127.0.0.1\", ->port:0)\n\
         $pa = wire::local_port(->socket:$a)\n$pb = wire::local_port(->socket:$b)\n\
         $n = wire::udp_send_to(->socket:$a, ->host:\"127.0.0.1\", ->port:$pb, ->text:\"hi\")\n\
         $ready = wire::wait_readable(->socket:$b, ->timeout_ms:2000)\n\
         $msg = wire::udp_recv(->socket:$b, ->max_bytes:32, ->timeout_ms:2000)\n$from = wire::last_sender(->socket:$b)\n\
         wire::close(move $a)\nwire::close(move $b)\n",
    );
    assert_eq!(num(&m, "n"), 2.0);
    assert!(truth(&m, "ready"));
    assert_eq!(text(&m, "msg"), "hi");
    assert!(text(&m, "from").starts_with("127.0.0.1:"));
    assert!(text(&m, "from").ends_with(&format!(":{}", num(&m, "pa") as u32)));
}

#[test]
fn wire_timeouts_and_failures_are_errors() {
    fails("wire-timeout", "$u $[wire::Socket] >> wire::udp_bind(->host:\"127.0.0.1\", ->port:0)\n$m = wire::udp_recv(->socket:$u, ->max_bytes:8, ->timeout_ms:50)\n", "timed out");
    fails("wire-refused", "$u $[wire::Socket] >> wire::tcp_listen(->host:\"127.0.0.1\", ->port:0)\n$p = wire::local_port(->socket:$u)\nwire::close(move $u)\n$c $[wire::Socket] >> wire::tcp_connect(->host:\"127.0.0.1\", ->port:$p, ->timeout_ms:500)\n", "connect");
    fails("wire-port", "$u $[wire::Socket] >> wire::tcp_listen(->host:\"127.0.0.1\", ->port:70000)\n", "port");
    fails("wire-name", "$ip = wire::resolve(->host:\"no-such-host.invalid\")\n", "resolve");
}

#[test]
fn strand_threads_return_results_and_join_consumes_the_handle() {
    let (m, _) = run(
        "strand-join",
        "def square($n $[number]) -> $[number] :: {\n    return $n * $n\n}\n\
         def greet($who $[string]) -> $[string] :: {\n    return \"hi \" + $who\n}\n\
         $t1 $[strand::Thread] >> strand::spawn(\"square\", 12)\n\
         $t2 $[strand::Thread] >> strand::spawn(\"greet\", \"there\")\n\
         $a = strand::join(move $t1)\n$b = strand::join(move $t2)\n",
    );
    assert_eq!(num(&m, "a"), 144.0);
    assert_eq!(text(&m, "b"), "hi there");
    rejects(
        "def f() :: {\n    $x = 1\n}\n$t $[strand::Thread] >> strand::spawn(\"f\")\nstrand::join(move $t)\n$u = strand::is_finished(->thread:$t)\n",
        "E0630",
    );
}

#[test]
fn strand_thread_failures_surface_at_join() {
    fails(
        "strand-fail",
        "def boom() -> $[number] :: {\n    $z = 0\n    return 1 // $z\n}\n$t $[strand::Thread] >> strand::spawn(\"boom\")\n$r = strand::join(move $t)\n",
        "division",
    );
    fails("strand-unknown", "$t $[strand::Thread] >> strand::spawn(\"nope\")\n", "no function");
    fails("strand-arity", "def f($a $[number]) :: {\n    $x = $a\n}\n$t $[strand::Thread] >> strand::spawn(\"f\")\n", "argument");
    rejects(
        "def f($a $[number]) :: {\n    $x = $a\n}\n$b $[raw::Block] >> raw::alloc(->bytes:8)\n$t $[strand::Thread] >> strand::spawn(\"f\", $b)\n",
        "E0305",
    );
}

#[test]
fn strand_threads_do_not_share_memory_but_share_synchronization_handles() {
    let (m, _) = run(
        "strand-atomic",
        "def work($a $[strand::Atomic], $times $[number]) :: {\n    $i = 0\n    while $i < $times :: {\n        strand::atomic_add(->atomic:$a, ->delta:1)\n        $i++\n    }\n}\n\
         $count $[strand::Atomic] = strand::atomic_new(->initial:0)\n\
         $t1 $[strand::Thread] >> strand::spawn(\"work\", $count, 500)\n$t2 $[strand::Thread] >> strand::spawn(\"work\", $count, 500)\n\
         $t3 $[strand::Thread] >> strand::spawn(\"work\", $count, 500)\n$t4 $[strand::Thread] >> strand::spawn(\"work\", $count, 500)\n\
         strand::join(move $t1)\nstrand::join(move $t2)\nstrand::join(move $t3)\nstrand::join(move $t4)\n\
         $total = strand::atomic_load(->atomic:$count)\n",
    );
    assert_eq!(num(&m, "total"), 2000.0);
}

#[test]
fn strand_mutexes_serialize_a_read_modify_write() {
    let (m, _) = run(
        "strand-mutex",
        "def bump($m $[strand::Mutex], $times $[number]) :: {\n    $i = 0\n    while $i < $times :: {\n        strand::lock(->mutex:$m)\n        $v = strand::mutex_get(->mutex:$m)\n        strand::mutex_set(->mutex:$m, ->value:$v + 1)\n        strand::unlock(->mutex:$m)\n        $i++\n    }\n}\n\
         $m $[strand::Mutex] = strand::mutex_new(->initial:0)\n\
         $t1 $[strand::Thread] >> strand::spawn(\"bump\", $m, 300)\n$t2 $[strand::Thread] >> strand::spawn(\"bump\", $m, 300)\n$t3 $[strand::Thread] >> strand::spawn(\"bump\", $m, 300)\n\
         strand::join(move $t1)\nstrand::join(move $t2)\nstrand::join(move $t3)\n\
         strand::lock(->mutex:$m)\n$total = strand::mutex_get(->mutex:$m)\nstrand::unlock(->mutex:$m)\n",
    );
    assert_eq!(num(&m, "total"), 900.0);
}

#[test]
fn strand_mutex_rules_are_enforced() {
    let head = "$m $[strand::Mutex] = strand::mutex_new(->initial:1)\n";
    fails("mutex-unlocked-get", &format!("{head}$v = strand::mutex_get(->mutex:$m)\n"), "lock");
    fails("mutex-unlocked-set", &format!("{head}strand::mutex_set(->mutex:$m, ->value:2)\n"), "lock");
    fails("mutex-unlock", &format!("{head}strand::unlock(->mutex:$m)\n"), "does not hold");
    fails("mutex-relock", &format!("{head}strand::lock(->mutex:$m)\nstrand::lock(->mutex:$m)\n"), "already");
    let (m, _) = run(
        "mutex-try",
        &format!("{head}$a = strand::try_lock(->mutex:$m)\n$b = strand::try_lock(->mutex:$m)\nstrand::unlock(->mutex:$m)\n$c = strand::try_lock(->mutex:$m)\nstrand::unlock(->mutex:$m)\n"),
    );
    assert!(truth(&m, "a") && !truth(&m, "b") && truth(&m, "c"));
}

#[test]
fn strand_try_lock_sees_a_lock_held_by_another_thread() {
    let (m, _) = run(
        "mutex-cross",
        "def hold($m $[strand::Mutex], $up $[strand::Channel], $down $[strand::Channel]) :: {\n    strand::lock(->mutex:$m)\n    strand::send(->channel:$up, ->value:\"locked\")\n    strand::recv(->channel:$down, ->timeout_ms:5000)\n    strand::unlock(->mutex:$m)\n}\n\
         $m $[strand::Mutex] = strand::mutex_new(->initial:0)\n$up $[strand::Channel] = strand::channel()\n$down $[strand::Channel] = strand::channel()\n\
         $t $[strand::Thread] >> strand::spawn(\"hold\", $m, $up, $down)\n\
         $sig = strand::recv(->channel:$up, ->timeout_ms:2000)\n$busy = strand::try_lock(->mutex:$m)\n\
         strand::send(->channel:$down, ->value:\"release\")\nstrand::join(move $t)\n$free = strand::try_lock(->mutex:$m)\n",
    );
    assert_eq!(text(&m, "sig"), "locked");
    assert!(!truth(&m, "busy"));
    assert!(truth(&m, "free"));
}

#[test]
fn strand_atomics_cover_every_operation() {
    let (m, _) = run(
        "strand-atomic-ops",
        "$a $[strand::Atomic] = strand::atomic_new(->initial:10)\n\
         $add = strand::atomic_add(->atomic:$a, ->delta:5)\n$sub = strand::atomic_sub(->atomic:$a, ->delta:3)\n\
         $and = strand::atomic_and(->atomic:$a, ->mask:6)\n$or = strand::atomic_or(->atomic:$a, ->mask:9)\n$xor = strand::atomic_xor(->atomic:$a, ->mask:3)\n\
         $cur = strand::atomic_load(->atomic:$a, ->order:\"acquire\")\nstrand::atomic_store(->atomic:$a, ->value:100, ->order:\"release\")\n\
         $swap = strand::atomic_swap(->atomic:$a, ->value:7, ->order:\"acqrel\")\n\
         $cas1 = strand::atomic_compare_swap(->atomic:$a, ->expected:7, ->desired:8)\n$cas2 = strand::atomic_compare_swap(->atomic:$a, ->expected:7, ->desired:9)\n\
         $final = strand::atomic_load(->atomic:$a, ->order:\"relaxed\")\nstrand::atomic_fence()\nstrand::atomic_fence(->order:\"acquire\")\n",
    );
    assert_eq!(num(&m, "add"), 10.0);
    assert_eq!(num(&m, "sub"), 15.0);
    assert_eq!(num(&m, "and"), 12.0);
    assert_eq!(num(&m, "or"), 4.0);
    assert_eq!(num(&m, "xor"), 13.0);
    assert_eq!(num(&m, "cur"), 14.0);
    assert_eq!(num(&m, "swap"), 100.0);
    assert!(truth(&m, "cas1") && !truth(&m, "cas2"));
    assert_eq!(num(&m, "final"), 8.0);
}

#[test]
fn strand_atomic_orderings_are_validated() {
    let head = "$a $[strand::Atomic] = strand::atomic_new()\n";
    fails("order-bad", &format!("{head}$v = strand::atomic_load(->atomic:$a, ->order:\"loose\")\n"), "order");
    fails("order-load", &format!("{head}$v = strand::atomic_load(->atomic:$a, ->order:\"release\")\n"), "release");
    fails("order-store", &format!("{head}strand::atomic_store(->atomic:$a, ->value:1, ->order:\"acquire\")\n"), "acquire");
    fails("order-fence", &format!("{head}strand::atomic_fence(->order:\"relaxed\")\n"), "relaxed");
    fails("atomic-frac", &format!("{head}strand::atomic_store(->atomic:$a, ->value:1.5)\n"), "whole");
    fails("atomic-big", &format!("{head}strand::atomic_store(->atomic:$a, ->value:10000000000000000)\n"), "2^53");
}

#[test]
fn strand_channels_carry_values_between_threads() {
    let (m, _) = run(
        "strand-channel",
        "def producer($c $[strand::Channel], $n $[number]) :: {\n    $i = 1\n    while $i <= $n :: {\n        strand::send(->channel:$c, ->value:$i)\n        $i++\n    }\n    strand::send(->channel:$c, ->value:\"done\")\n}\n\
         $c $[strand::Channel] = strand::channel(->capacity:4)\n\
         $t $[strand::Thread] >> strand::spawn(\"producer\", $c, 20)\n\
         $sum = 0\n$going = true\n\
         while $going :: {\n    $v = strand::recv(->channel:$c, ->timeout_ms:5000)\n    if $v == \"done\" :: {\n        $going = false\n    } else :: {\n        $sum += $v\n    }\n}\n\
         strand::join(move $t)\n$pending = strand::pending(->channel:$c)\n",
    );
    assert_eq!(num(&m, "sum"), 210.0);
    assert_eq!(num(&m, "pending"), 0.0);
}

#[test]
fn strand_channels_time_out_close_and_validate() {
    let (m, _) = run(
        "strand-channel-edges",
        "$c $[strand::Channel] = strand::channel()\n\
         $none = strand::recv(->channel:$c, ->timeout_ms:20)\n$sent = strand::send(->channel:$c, ->value:\"a\")\n$p = strand::pending(->channel:$c)\n\
         $closed0 = strand::is_closed(->channel:$c)\nstrand::close(->channel:$c)\n$closed1 = strand::is_closed(->channel:$c)\n\
         $drain = strand::recv(->channel:$c, ->timeout_ms:20)\n$after = strand::recv(->channel:$c, ->timeout_ms:20)\n",
    );
    assert_eq!(global(&m, "none"), Value::Nil);
    assert!(truth(&m, "sent"));
    assert_eq!(num(&m, "p"), 1.0);
    assert!(!truth(&m, "closed0") && truth(&m, "closed1"));
    assert_eq!(text(&m, "drain"), "a");
    assert_eq!(global(&m, "after"), Value::Nil);
    fails("chan-nil", "$c $[strand::Channel] = strand::channel()\nstrand::send(->channel:$c, ->value:nil)\n", "nil");
    let (closed, _) = run("chan-closed-send", "$c $[strand::Channel] = strand::channel()\nstrand::close(->channel:$c)\n$ok = strand::send(->channel:$c, ->value:1)\n");
    assert!(!truth(&closed, "ok"));
    fails(
        "chan-cap",
        "$c $[strand::Channel] = strand::channel()\n$b $[raw::Block] >> raw::alloc(->bytes:8)\nstrand::send(->channel:$c, ->value:$b)\n",
        "cannot",
    );
}

#[test]
fn strand_bounded_channels_apply_back_pressure() {
    let (m, _) = run(
        "strand-bounded",
        "def drain($c $[strand::Channel], $done $[strand::Atomic]) :: {\n    $i = 0\n    while $i < 10 :: {\n        strand::recv(->channel:$c, ->timeout_ms:5000)\n        strand::atomic_add(->atomic:$done, ->delta:1)\n        $i++\n    }\n}\n\
         $c $[strand::Channel] = strand::channel(->capacity:2)\n$done $[strand::Atomic] = strand::atomic_new()\n\
         $t $[strand::Thread] >> strand::spawn(\"drain\", $c, $done)\n\
         $i = 0\nwhile $i < 10 :: {\n    strand::send(->channel:$c, ->value:$i)\n    $i++\n}\nstrand::join(move $t)\n$total = strand::atomic_load(->atomic:$done)\n",
    );
    assert_eq!(num(&m, "total"), 10.0);
}

#[test]
fn strand_thread_ids_differ_and_threads_can_report_completion() {
    let (m, _) = run(
        "strand-ids",
        "def ident() -> $[number] :: {\n    return strand::current_id()\n}\n\
         $main = strand::current_id()\n$t $[strand::Thread] >> strand::spawn(\"ident\")\n$other = strand::join(move $t)\n\
         def nap() :: {\n    clock::sleep(->milliseconds:30)\n}\n\
         $s $[strand::Thread] >> strand::spawn(\"nap\")\n$early = strand::is_finished(->thread:$s)\nstrand::join(move $s)\nstrand::yield_now()\n",
    );
    assert_ne!(num(&m, "main"), num(&m, "other"));
    assert!(!truth(&m, "early"));
}

#[test]
fn strand_threads_cannot_exit_the_process() {
    fails("strand-exit", "def quit() :: {\n    host::exit(->code:3)\n}\n$t $[strand::Thread] >> strand::spawn(\"quit\")\n$r = strand::join(move $t)\n", "thread");
}

#[test]
fn strand_threads_can_run_yielding_functions() {
    let (m, _) = run(
        "strand-yield",
        "def ticker($a $[strand::Atomic]) :: {\n    $n = 0\n    while $n < 3 :: {\n        %sync : yield(1)\n        strand::atomic_add(->atomic:$a, ->delta:1)\n        $n++\n    }\n}\n\
         $a $[strand::Atomic] = strand::atomic_new()\n$t $[strand::Thread] >> strand::spawn(\"ticker\", $a)\n$r = strand::join(move $t)\n$ticks = strand::atomic_load(->atomic:$a)\n",
    );
    assert_eq!(num(&m, "ticks"), 3.0);
    assert_eq!(global(&m, "r"), Value::Nil);
}

#[test]
fn programs_using_the_new_modules_survive_a_bytecode_round_trip() {
    let source = "$b $[raw::Block] >> raw::alloc(->bytes:8)\nraw::store(->block:$b, ->offset:0, ->type:\"u16\", ->value:513)\n$v = raw::load(->block:$b, ->offset:1, ->type:\"u8\")\nraw::free(move $b)\n\
                  $a $[strand::Atomic] = strand::atomic_new(->initial:4)\n$w = strand::atomic_add(->atomic:$a, ->delta:1)\n";
    let built = build(source);
    let program = built.program.as_ref().unwrap();
    let image = codec::encode(program, None);
    let decoded = codec::decode(&image).unwrap();
    let mut machine = Machine::new(sandbox("roundtrip"), Box::new(SharedBuf::new()));
    machine.run_main(&decoded.program).unwrap();
    assert_eq!(num(&machine, "v"), 2.0);
    assert_eq!(num(&machine, "w"), 4.0);
}

#[test]
fn handle_values_cannot_be_embedded_as_constants_in_an_image() {
    let built = build("$a = 1\n");
    let program = built.program.as_ref().unwrap();
    let mut image = codec::encode(program, None);
    let marker = image.len();
    image.push(9);
    assert!(marker < image.len());
    assert!(codec::decode(&image).is_err());
}

#[test]
fn type_checking_covers_the_handle_types() {
    rejects("$b $[raw::Block] >> raw::alloc(->bytes:8)\n$n = raw::popcount(->value:$b)\n", "E0305");
    rejects("$l $[list::List] >> raw::alloc(->bytes:8)\n", "E0302");
    rejects("$b = raw::alloc(->bytes:8)\n", "E0606");
    rejects("$a $[strand::Atomic] >> strand::atomic_new()\n", "E0101");
    accepts("$a $[strand::Atomic] = strand::atomic_new()\n$b = $a\n");
}

#[test]
fn bridge_is_the_name_of_the_foreign_function_module() {
    assert!(!errors(&build("$lib $[ffi::Lib] >> ffi::open(->path:\"x\")\n")).is_empty());
    accepts("$lib $[bridge::Lib] >> bridge::open(->path:\"libm.so.6\")\nbridge::close(move $lib)\n");
}

#[test]
fn the_new_modules_are_ambient_where_documented_and_capabilities_elsewhere() {
    accepts("$x = calc::sqrt(->value:4)\n$y = host::os()\n$z = clock::monotonic_ns()\n");
    rejects("def f() :: {\n    $b $[raw::Block] >> raw::alloc(->bytes:8)\n    $d = 1\n}\n$s = f(1)\n", "E0401");
}

#[test]
fn print_through_the_sink_still_works_next_to_the_modules() {
    let (_, out) = run(
        "sink",
        &format!("{OUT}emit $out {{\n    io::push(str::format(\"{{:>4}}|{{:<4}}|\\n\", calc::floor(->value:2.5), \"ab\"))\n}}\n"),
    );
    assert_eq!(out, "   2|ab  |\n");
}

#[test]
fn the_linear_package_passes_its_own_fabric_tests() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/vectors");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["test", "--headless"])
        .arg(&root)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{report}");
    assert!(report.contains(" 0 failed"), "{report}");
}

#[test]
fn the_vectors_example_runs_end_to_end() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/vectors");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fabric")).args(["run", "--headless"]).arg(&root).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ndc = (0.0000, 0.0000, 0.9019)\n");
}
